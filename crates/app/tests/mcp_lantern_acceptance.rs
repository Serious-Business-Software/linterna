//! Acceptance over MCP: an agent opens Lantern with the bot, steps it to the escape, saves the replay and verifies it.

use rmcp::model::{CallToolRequestParams, CallToolResult};
use rmcp::service::RunningService;
use rmcp::transport::TokioChildProcess;
use rmcp::{RoleClient, ServiceExt};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

type Session = RunningService<RoleClient, ()>;

/// A scratch directory removed with everything in it when dropped, even if the test panics.
struct ScratchDir(PathBuf);

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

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
    client
        .peer()
        .call_tool(CallToolRequestParams::new(name).with_arguments(args))
        .await
        .unwrap()
}

async fn ok(client: &Session, name: &'static str, args: Value) -> Value {
    let result = call(client, name, args).await;
    assert_eq!(result.is_error, Some(false), "{name}: {result:?}");
    result.structured_content.unwrap()
}

#[test]
fn an_agent_steps_the_lantern_bot_to_the_exit_and_verifies_the_replay_over_mcp() {
    let dir = std::env::temp_dir().join(format!("linterna-lantern-accept-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let root = ScratchDir(dir.canonicalize().unwrap());
    with_server(&root.0, |client| async move {
        let opened = ok(
            &client,
            "open",
            json!({"game": "lantern", "seed": 1, "sets": ["/bot=true"]}),
        )
        .await;
        let s = opened["session"].as_str().unwrap().to_string();
        // Step a little at a time until the escape event: the bot escapes seed 1 at tick 240.
        let mut escaped_at = None;
        for _ in 0..40 {
            let stepped = ok(&client, "step", json!({"session": s, "ticks": 10})).await;
            let events = stepped["events"].as_array().cloned().unwrap_or_default();
            if events.iter().any(|e| e["kind"] == "escaped")
                || stepped["tick"].as_u64() >= Some(240)
            {
                escaped_at = stepped["tick"].as_u64();
                break;
            }
        }
        assert_eq!(escaped_at, Some(240));
        let phase = ok(&client, "state", json!({"session": s, "pointer": "/phase"})).await;
        assert_eq!(phase["value"], "Escaped");
        let ticks = ok(&client, "state", json!({"session": s, "pointer": "/ticks"})).await;
        assert_eq!(ticks["value"], 240);
        let saved = ok(
            &client,
            "save",
            json!({"session": s, "path": "lantern-bot.json"}),
        )
        .await;
        assert_eq!(saved["ticks"], 240);
        let verified = ok(&client, "verify", json!({"path": "lantern-bot.json"})).await;
        assert_eq!(verified["ok"], true, "{verified}");
        client.cancel().await.unwrap();
    });
}
