use rmcp::model::{
    CallToolRequest, CallToolRequestParams, CallToolResult, CancelledNotification,
    CancelledNotificationParam, ClientNotification, ClientRequest, ProgressNotificationParam,
};
use rmcp::service::{NotificationContext, PeerRequestOptions, RunningService};
use rmcp::transport::TokioChildProcess;
use rmcp::{ClientHandler, RoleClient, ServiceError, ServiceExt};
use serde_json::{Value, json};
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

/// Runs `body` against a fresh `linterna mcp` child, then shuts the child down (closing its stdin, then waiting for
/// it to exit, killing it only if it does not).
fn with_server<F: Future<Output = ()>>(
    body: impl FnOnce(Session, mpsc::UnboundedReceiver<ProgressNotificationParam>) -> F,
) {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut cmd = tokio::process::Command::new(env!("CARGO_BIN_EXE_linterna"));
        cmd.arg("mcp");
        let transport = TokioChildProcess::new(cmd).unwrap();
        let (tx, rx) = mpsc::unbounded_channel();
        let client = Client { progress: tx }.serve(transport).await.unwrap();
        body(client, rx).await;
    });
}

async fn call(client: &Session, name: &'static str, args: Value) -> CallToolResult {
    let Value::Object(args) = args else {
        panic!("arguments must be an object");
    };
    let params = CallToolRequestParams::new(name).with_arguments(args);
    client.peer().call_tool(params).await.unwrap()
}

/// The structured content of a successful call.
async fn ok(client: &Session, name: &'static str, args: Value) -> Value {
    let result = call(client, name, args).await;
    assert_eq!(result.is_error, Some(false), "{result:?}");
    result.structured_content.unwrap()
}

async fn open_bots(client: &Session) -> String {
    let sets = ["/p1=\"bot\"", "/p2=\"bot\""];
    let opened = ok(
        client,
        "open",
        json!({"game": "pong", "seed": 1, "sets": sets}),
    )
    .await;
    opened["session"].as_str().unwrap().to_string()
}

#[test]
fn progress_and_cancel() {
    with_server(|client, mut progress| async move {
        let session = open_bots(&client).await;
        let args = json!({"session": session, "ticks": 1_000_000});
        let Value::Object(args) = args else {
            unreachable!()
        };
        let request = CallToolRequest::new(CallToolRequestParams::new("step").with_arguments(args));
        let handle = (client.peer())
            .send_cancellable_request(
                ClientRequest::CallToolRequest(request),
                PeerRequestOptions::no_options(),
            )
            .await
            .unwrap();
        let first = tokio::time::timeout(Duration::from_secs(20), progress.recv())
            .await
            .expect("a progress notification")
            .unwrap();
        assert_eq!(first.progress_token, handle.progress_token);
        assert_eq!(first.total, Some(1_000_000.0));
        assert!(first.progress >= 1000.0, "{first:?}");
        // Cancel by notification while keeping the handle, so the request's own outcome can be checked. The server
        // stops the step at a whole tick and, as the protocol requires, sends no response for it.
        let cancel = CancelledNotificationParam::new(Some(handle.id.clone()), Some("test".into()));
        let notification =
            ClientNotification::CancelledNotification(CancelledNotification::new(cancel));
        client.peer().send_notification(notification).await.unwrap();
        let outcome = handle.await_response().await;
        assert!(
            matches!(outcome, Err(ServiceError::Cancelled { .. })),
            "{outcome:?}"
        );
        let hash = ok(&client, "hash", json!({"session": session})).await;
        let tick = hash["tick"].as_u64().unwrap();
        assert!(tick > 0 && tick < 1_000_000, "{hash}");
        client.cancel().await.unwrap();
    });
}
