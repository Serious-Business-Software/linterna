use rmcp::model::{CallToolRequestParams, CallToolResult};
use rmcp::service::RunningService;
use rmcp::transport::TokioChildProcess;
use rmcp::{RoleClient, ServiceExt};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

type Session = RunningService<RoleClient, ()>;

/// A scratch directory that is removed with everything in it when dropped, even if the test panics.
struct ScratchDir(PathBuf);

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(name: &str) -> ScratchDir {
    let dir = std::env::temp_dir().join(format!("linterna-accept-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    ScratchDir(dir.canonicalize().unwrap())
}

/// Runs `body` against a fresh `linterna mcp --root <root>` child. The body ends with `client.cancel()`, which closes
/// the child's stdin and waits for it to exit (killing it only if it does not).
fn with_server<F: Future<Output = ()>>(root: &Path, body: impl FnOnce(Session) -> F) {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut cmd = tokio::process::Command::new(env!("CARGO_BIN_EXE_linterna"));
        cmd.arg("mcp").arg("--root").arg(root);
        let transport = TokioChildProcess::new(cmd).unwrap();
        body(().serve(transport).await.unwrap()).await;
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
    assert_eq!(result.is_error, Some(false), "{name}: {result:?}");
    result.structured_content.unwrap()
}

/// Player 0 (the left paddle) holding `axis`; the other players idle.
fn hold(axis: [i8; 2]) -> Value {
    let idle = json!({"axis": [0, 0], "buttons": 0});
    json!({"players": [{"axis": axis, "buttons": 0}, idle, idle, idle]})
}

#[test]
fn the_server_tells_an_agent_where_to_start() {
    let root = scratch("instructions");
    with_server(&root.0, |client| async move {
        let info = client.peer_info().expect("the server's initialize answer");
        let text = info.instructions.clone().expect("server instructions");
        for word in ["games", "schema", "open", "step", "state", "save", "verify"] {
            assert!(
                text.contains(word),
                "the instructions never mention {word}: {text}"
            );
        }
        client.cancel().await.unwrap();
    });
}

#[test]
fn an_agent_plays_pong_branches_and_verifies_over_mcp() {
    let root = scratch("script");
    let dir = root.0.clone();
    with_server(&root.0, |client| async move {
        let opened = ok(&client, "open", json!({"game": "pong", "seed": 1})).await;
        let up = opened["session"].as_str().unwrap().to_string();
        let stepped = ok(
            &client,
            "step",
            json!({"session": up, "ticks": 600, "inputs": hold([0, 1])}),
        )
        .await;
        assert_eq!(stepped["tick"], 600);

        let whole = ok(&client, "state", json!({"session": up})).await;
        assert_eq!(whole["tick"], 600);
        let up_paddle = whole["value"]["paddle_y"][0].clone();
        assert!(up_paddle.is_i64(), "no left paddle in {whole}");
        let pointed = ok(
            &client,
            "state",
            json!({"session": up, "pointer": "/paddle_y/0"}),
        )
        .await;
        assert_eq!(pointed["value"], up_paddle);

        let captured = ok(
            &client,
            "capture",
            json!({"session": up, "size": [640, 360]}),
        )
        .await;
        assert_eq!(captured["size"], json!([640, 360]));
        let png = PathBuf::from(captured["path"].as_str().unwrap());
        assert!(png.starts_with(&dir), "{}", png.display());
        assert!(std::fs::read(&png).unwrap().starts_with(b"\x89PNG"));
        assert!(!captured["description"].as_str().unwrap().is_empty());

        let forked = ok(&client, "fork", json!({"session": up})).await;
        let down = forked["session"].as_str().unwrap().to_string();
        assert_ne!(down, up);
        assert_eq!(forked["hash"], stepped["hash"]);
        let rewound = ok(&client, "seek", json!({"session": down, "tick": 0})).await;
        assert_eq!(rewound["hash"], opened["hash"]);
        let stepped_down = ok(
            &client,
            "step",
            json!({"session": down, "ticks": 600, "inputs": hold([0, -1])}),
        )
        .await;
        assert_eq!(stepped_down["tick"], 600);
        let down_paddle = ok(
            &client,
            "state",
            json!({"session": down, "pointer": "/paddle_y/0"}),
        )
        .await;
        assert_ne!(
            down_paddle["value"], up_paddle,
            "holding down ended where holding up did"
        );

        for (session, file) in [(&up, "up.json"), (&down, "down.json")] {
            let saved = ok(&client, "save", json!({"session": session, "path": file})).await;
            assert_eq!(saved["ticks"], 600);
            let verified = ok(&client, "verify", json!({"path": file})).await;
            assert_eq!(verified["ok"], true, "{file}: {verified}");
        }
        client.cancel().await.unwrap();
    });
}
