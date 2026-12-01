use rmcp::model::{
    CallToolRequest, CallToolRequestParams, CancelledNotification, CancelledNotificationParam,
    ClientNotification, ClientRequest, ErrorCode, ProgressNotificationParam,
};
use rmcp::service::{NotificationContext, PeerRequestOptions, RequestHandle, RunningService};
use rmcp::transport::TokioChildProcess;
use rmcp::{ClientHandler, RoleClient, ServiceError, ServiceExt};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::sync::mpsc;

/// An MCP client that forwards every progress notification it receives.
struct Client {
    progress: mpsc::UnboundedSender<ProgressNotificationParam>,
}

impl ClientHandler for Client {
    async fn on_progress(
        &self,
        params: ProgressNotificationParam,
        _context: NotificationContext<RoleClient>,
    ) {
        let _ = self.progress.send(params);
    }
}

type Session = RunningService<RoleClient, Client>;

/// A scratch directory that is removed with everything in it when dropped, even if the test panics.
struct ScratchDir(PathBuf);

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(name: &str) -> ScratchDir {
    let dir = std::env::temp_dir().join(format!("linterna-review-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    ScratchDir(dir.canonicalize().unwrap())
}

/// Runs `body` against a fresh `linterna mcp --root <root>` child; each body ends with `client.cancel()`, which
/// closes the child's stdin and waits for it to exit (killing it only if it does not).
fn with_server<F: Future<Output = ()>>(
    root: &Path,
    body: impl FnOnce(Session, mpsc::UnboundedReceiver<ProgressNotificationParam>) -> F,
) {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut cmd = tokio::process::Command::new(env!("CARGO_BIN_EXE_linterna"));
        cmd.arg("mcp").arg("--root").arg(root);
        let transport = TokioChildProcess::new(cmd).unwrap();
        let (tx, rx) = mpsc::unbounded_channel();
        let client = Client { progress: tx }.serve(transport).await.unwrap();
        body(client, rx).await;
    });
}

fn params(name: &'static str, args: Value) -> CallToolRequestParams {
    let Value::Object(args) = args else {
        panic!("arguments must be an object");
    };
    CallToolRequestParams::new(name).with_arguments(args)
}

/// The structured content of a successful call.
async fn ok(client: &Session, name: &'static str, args: Value) -> Value {
    let result = client.peer().call_tool(params(name, args)).await.unwrap();
    assert_eq!(result.is_error, Some(false), "{name}: {result:?}");
    result.structured_content.unwrap()
}

async fn send(client: &Session, name: &'static str, args: Value) -> RequestHandle<RoleClient> {
    let request = CallToolRequest::new(params(name, args));
    (client.peer())
        .send_cancellable_request(
            ClientRequest::CallToolRequest(request),
            PeerRequestOptions::no_options(),
        )
        .await
        .unwrap()
}

async fn cancel(client: &Session, handle: &RequestHandle<RoleClient>) {
    let cancel = CancelledNotificationParam::new(Some(handle.id.clone()), Some("test".into()));
    let notification =
        ClientNotification::CancelledNotification(CancelledNotification::new(cancel));
    client.peer().send_notification(notification).await.unwrap();
}

#[test]
fn root_help_names_the_capture_default() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_linterna"))
        .args(["mcp", "--help"])
        .output()
        .unwrap();
    let help = String::from_utf8(out.stdout).unwrap();
    assert!(help.contains(".linterna/captures"), "{help}");
    assert!(!help.contains("temp directory"), "{help}");
}

#[test]
fn a_call_cancelled_while_queued_never_runs() {
    let root = scratch("queued");
    with_server(&root.0, |client, mut progress| async move {
        ok(&client, "open", json!({"game": "pong", "seed": 1})).await;
        ok(&client, "open", json!({"game": "pong", "seed": 1})).await;
        // Five pipelined steps keep the engine busy for a while even in a release build, where one step of a million
        // ticks takes a fraction of a second. The close arrives after them all, so it queues behind them.
        let mut steps = Vec::new();
        for _ in 0..5 {
            let args = json!({"session": "s1", "ticks": 1_000_000});
            steps.push(send(&client, "step", args).await);
        }
        tokio::time::timeout(Duration::from_secs(20), progress.recv())
            .await
            .expect("a step to hold the engine")
            .unwrap();
        let close = send(&client, "close", json!({"session": "s2"})).await;
        // The client writes each message from its own task, so give the close a moment to reach the server before
        // its cancel does.
        tokio::time::sleep(Duration::from_millis(50)).await;
        cancel(&client, &close).await;
        let outcome = close.await_response().await;
        assert!(
            matches!(outcome, Err(ServiceError::Cancelled { .. })),
            "{outcome:?}"
        );
        for step in &steps {
            cancel(&client, step).await;
        }
        for step in steps {
            let _ = step.await_response().await;
        }
        let still_open = ok(&client, "hash", json!({"session": "s2"})).await;
        assert_eq!(still_open["tick"], 0);
        client.cancel().await.unwrap();
    });
}

#[test]
fn an_unknown_tool_is_a_protocol_error() {
    let root = scratch("unknown");
    with_server(&root.0, |client, _| async move {
        let outcome = client.peer().call_tool(params("fly", json!({}))).await;
        match outcome {
            Err(ServiceError::McpError(e)) => {
                assert_eq!(e.code, ErrorCode::INVALID_PARAMS, "{e:?}");
                assert!(e.message.contains("fly"), "{e:?}");
            }
            other => panic!("expected a protocol error, got {other:?}"),
        }
        client.cancel().await.unwrap();
    });
}

#[test]
fn every_tool_answers_with_its_declared_response() {
    let root = scratch("tags");
    with_server(&root.0, |client, _| async move {
        let tools = client.peer().list_all_tools().await.unwrap();
        let calls: [(&'static str, Value); 13] = [
            ("games", json!({})),
            ("schema", json!({"game": "pong"})),
            ("open", json!({"game": "pong", "seed": 1})),
            ("step", json!({"session": "s1", "ticks": 10})),
            ("seek", json!({"session": "s1", "tick": 5})),
            ("state", json!({"session": "s1", "pointer": "/scores"})),
            ("capture", json!({"session": "s1", "size": [64, 36]})),
            ("hash", json!({"session": "s1"})),
            ("fork", json!({"session": "s1"})),
            ("save", json!({"session": "s1", "path": "s1.json"})),
            ("load", json!({"path": "s1.json"})),
            ("verify", json!({"path": "s1.json"})),
            ("close", json!({"session": "s2"})),
        ];
        for (name, args) in calls {
            let tool = tools.iter().find(|t| t.name == name).unwrap();
            let declared = &tool.output_schema.as_ref().unwrap()["properties"]["response"];
            let answer = ok(&client, name, args).await;
            assert_eq!(answer["response"], declared["const"], "{name}: {answer}");
        }
        client.cancel().await.unwrap();
    });
}
