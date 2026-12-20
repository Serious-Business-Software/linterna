//! Replay-queries contract test 16 over MCP: the server lists `query`, and an agent asks why a Lantern wanderer moved
//! by reading its `wanderer.step` probes, the tool result's text being the answer's summary.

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
    let result = client
        .peer()
        .call_tool(CallToolRequestParams::new(name).with_arguments(args))
        .await
        .unwrap();
    assert_eq!(result.is_error, Some(false), "{name}: {result:?}");
    result
}

async fn ok(client: &Session, name: &'static str, args: Value) -> Value {
    call(client, name, args).await.structured_content.unwrap()
}

#[test]
fn an_agent_asks_why_a_lantern_wanderer_moved_over_mcp() {
    let dir = std::env::temp_dir().join(format!("linterna-rq-front-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let root = ScratchDir(dir.canonicalize().unwrap());
    with_server(&root.0, |client| async move {
        let tools = client.peer().list_all_tools().await.unwrap();
        let query = tools
            .iter()
            .find(|t| t.name == "query")
            .expect("a query tool");
        let schema = serde_json::to_string(&query.input_schema).unwrap();
        assert!(
            schema.contains("questions") && schema.contains("probes"),
            "{schema}"
        );
        let opened = ok(
            &client,
            "open",
            json!({"game": "lantern", "seed": 1, "sets": ["/bot=true"]}),
        )
        .await;
        let s = opened["session"].as_str().unwrap().to_string();
        ok(&client, "step", json!({"session": s, "ticks": 240})).await;
        ok(&client, "save", json!({"session": s, "path": "run.json"})).await;
        let questions = json!([
            {"name": "steps", "probes": {"kind": "wanderer.step"}},
            {"name": "everything", "probes": {}},
        ]);
        let result = call(
            &client,
            "query",
            json!({"path": "run.json", "questions": questions}),
        )
        .await;
        let text = result.content[0].as_text().unwrap().text.clone();
        let answer = result.structured_content.unwrap();
        assert_eq!(answer["response"], "queried");
        assert_eq!(
            text,
            answer["summary"].as_str().unwrap(),
            "the tool's text is the summary"
        );
        let steps = answer["results"][0]["matches"].as_array().unwrap().clone();
        assert!(!steps.is_empty(), "wanderers choose cells: {answer}");
        assert_eq!(
            answer["results"][1]["matches"],
            json!(steps),
            "Lantern probes only wanderer.step"
        );
        let m = (steps.iter())
            .find(|m| !m["value"]["chose"].is_null())
            .expect("a wanderer moves");
        let (t, id) = (m["tick"].as_u64().unwrap(), m["id"].as_u64().unwrap());
        let pointer = format!("/wanderers/{id}/mover/at");
        let look = json!([
            {"values": {"pointers": [pointer], "at": [t - 1]}},
            {"probes": {"kind": "wanderer.step", "id": id}},
        ]);
        let args = json!({"path": "run.json", "questions": look, "from": t - 1, "to": t});
        let answer = ok(&client, "query", args).await;
        let before = &answer["results"][0]["matches"][0]["values"][&pointer];
        assert_eq!(
            *before, m["value"]["at"],
            "the probe's `at` is where the wanderer stood"
        );
        assert_eq!(answer["results"][1]["matches"], json!([m]));
        client.cancel().await.unwrap();
    });
}
