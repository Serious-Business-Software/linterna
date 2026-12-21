use agent::{Engine, NoProgress, parse_command};
use rmcp::model::CallToolRequestParams;
use rmcp::transport::TokioChildProcess;
use rmcp::{RoleClient, ServiceExt};
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static COUNTER: AtomicU32 = AtomicU32::new(0);

struct ScratchDir(PathBuf);

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(label: &str) -> ScratchDir {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "linterna-max-events-{}-{nanos}-{n}-{label}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    ScratchDir(dir.canonicalize().unwrap())
}

fn as_repl(answer: &Value) -> Value {
    let mut out = answer.clone();
    let map = out.as_object_mut().unwrap();
    map.entry("ok").or_insert(Value::Bool(true));
    out
}

fn through_library(root: &Path, commands: &[String]) -> Vec<Value> {
    let mut engine = Engine::with_root(app::registry::agent_registry(), root).unwrap();
    commands
        .iter()
        .map(|line| {
            let response = parse_command(line)
                .and_then(|cmd| engine.execute(cmd, &NoProgress))
                .unwrap_or_else(|e| panic!("{line}: {e}"));
            serde_json::to_value(response).unwrap()
        })
        .collect()
}

fn through_repl(root: &Path, commands: &[String]) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_linterna"))
        .args(["repl", "--root"])
        .arg(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for line in commands {
        writeln!(stdin, "{line}").unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn through_mcp(root: &Path, commands: &[String]) -> (Vec<Value>, Vec<String>) {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut cmd = tokio::process::Command::new(env!("CARGO_BIN_EXE_linterna"));
        cmd.arg("mcp").arg("--root").arg(root);
        let client: rmcp::service::RunningService<RoleClient, ()> =
            ().serve(TokioChildProcess::new(cmd).unwrap())
                .await
                .unwrap();
        let mut answers = Vec::new();
        let mut texts = Vec::new();
        for line in commands {
            let Value::Object(mut args) = serde_json::from_str(line).unwrap() else {
                panic!("expected object: {line}");
            };
            let Some(Value::String(name)) = args.remove("command") else {
                panic!("missing command: {line}");
            };
            let params = CallToolRequestParams::new(name).with_arguments(args);
            let result = client.peer().call_tool(params).await.unwrap();
            assert_eq!(result.is_error, Some(false), "{line}: {result:?}");
            texts.push(result.content[0].as_text().unwrap().text.clone());
            answers.push(result.structured_content.unwrap());
        }
        client.cancel().await.unwrap();
        (answers, texts)
    })
}

#[test]
fn mcp_step_schema_exposes_max_events_and_events_omitted() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut cmd = tokio::process::Command::new(env!("CARGO_BIN_EXE_linterna"));
        cmd.arg("mcp");
        let client = ().serve(TokioChildProcess::new(cmd).unwrap()).await.unwrap();
        let tools = client.peer().list_all_tools().await.unwrap();
        let step = tools.iter().find(|t| t.name == "step").unwrap();
        let max_events = &step.input_schema["properties"]["max_events"];
        assert!(
            max_events.is_object(),
            "step input schema missing max_events: {}",
            Value::Object((*step.input_schema).clone())
        );
        assert_eq!(max_events["minimum"], 0);
        assert_eq!(step.input_schema["required"], json!(["session", "ticks"]));
        let output = step.output_schema.as_ref().unwrap();
        let omitted = &output["properties"]["events_omitted"];
        assert_eq!(omitted["type"], "integer", "{omitted}");
        assert_eq!(omitted["minimum"], 0, "{omitted}");
        client.cancel().await.unwrap();
    });
}

#[test]
fn step_max_events_matches_across_library_repl_and_mcp() {
    let commands = vec![
        r#"{"command":"open","game":"pong","seed":1}"#.to_string(),
        r#"{"command":"step","session":"s1","ticks":600,"inputs":{"players":[{"axis":[0,1]}]},"max_events":2}"#.to_string(),
        r#"{"command":"save","session":"s1","path":"capped.json"}"#.to_string(),
        r#"{"command":"verify","path":"capped.json"}"#.to_string(),
        r#"{"command":"open","game":"pong","seed":1}"#.to_string(),
        r#"{"command":"step","session":"s2","ticks":600,"inputs":{"players":[{"axis":[0,1]}]},"max_events":0}"#.to_string(),
    ];
    let roots = [scratch("lib"), scratch("repl"), scratch("mcp")];
    let lib = through_library(&roots[0].0, &commands);
    let rep = through_repl(&roots[1].0, &commands);
    let (mcp, texts) = through_mcp(&roots[2].0, &commands);

    assert_eq!(lib[1]["events"].as_array().unwrap().len(), 2);
    assert_eq!(lib[1]["events_omitted"], 2);
    assert_eq!(lib[3]["ok"], true);
    assert_eq!(lib[5]["events"], json!([]));
    assert_eq!(lib[5]["events_omitted"], 4);

    assert!(texts[1].contains("2 events (2 omitted)"), "{}", texts[1]);
    assert!(texts[5].contains("0 events (4 omitted)"), "{}", texts[5]);

    for i in [0, 1, 3, 4, 5] {
        assert_eq!(as_repl(&lib[i]), rep[i], "library vs repl at {i}");
        assert_eq!(lib[i], mcp[i], "library vs mcp at {i}");
    }
}
