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
        "linterna-mcp-save-compact-{}-{nanos}-{n}-{label}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    ScratchDir(dir.canonicalize().unwrap())
}

fn relative(value: Value, root: &str) -> Value {
    match value {
        Value::String(s) => match s.strip_prefix(root) {
            Some(rest) => Value::String(format!("<root>{rest}")),
            None => Value::String(s),
        },
        Value::Array(items) => Value::Array(items.into_iter().map(|v| relative(v, root)).collect()),
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(k, v)| (k, relative(v, root)))
                .collect(),
        ),
        other => other,
    }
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

fn through_mcp(root: &Path, commands: &[String]) -> Vec<Value> {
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
            answers.push(result.structured_content.unwrap());
        }
        client.cancel().await.unwrap();
        answers
    })
}

#[test]
fn mcp_save_schema_exposes_optional_compact_flag_and_rejects_bad_type() {
    let root = scratch("schema");
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut cmd = tokio::process::Command::new(env!("CARGO_BIN_EXE_linterna"));
        cmd.arg("mcp").arg("--root").arg(&root.0);
        let client = ().serve(TokioChildProcess::new(cmd).unwrap()).await.unwrap();
        let info = client.peer_info().unwrap();
        let instructions = info.instructions.as_deref().unwrap_or("");
        assert!(
            instructions.contains("compact"),
            "MCP instructions should mention compact save: {instructions}"
        );

        let tools = client.peer().list_all_tools().await.unwrap();
        let save = tools.iter().find(|t| t.name == "save").unwrap();
        let save_desc = save.description.as_deref().unwrap_or("");
        assert!(
            save_desc.contains("compact"),
            "save tool description should mention compact: {save_desc}"
        );
        let compact = &save.input_schema["properties"]["compact"];
        assert!(
            compact.is_object(),
            "save input schema missing compact: {}",
            Value::Object((*save.input_schema).clone())
        );
        assert_eq!(compact["type"], json!(["boolean", "null"]), "{compact}");
        assert_eq!(compact["default"], json!(false), "{compact}");
        assert!(compact.get("format").is_none(), "{compact}");

        let required = save.input_schema["required"]
            .as_array()
            .expect("required array");
        assert!(required.contains(&json!("session")));
        assert!(required.contains(&json!("path")));
        assert!(
            !required.contains(&json!("compact")),
            "compact must be optional: {required:?}"
        );

        let mut bad_args = serde_json::Map::new();
        bad_args.insert("session".into(), json!("s1"));
        bad_args.insert("path".into(), json!("bad.json"));
        bad_args.insert("compact".into(), json!("true"));
        let result = client
            .peer()
            .call_tool(CallToolRequestParams::new("save").with_arguments(bad_args))
            .await
            .unwrap();
        assert_eq!(result.is_error, Some(true), "{result:?}");
        let err = result.structured_content.unwrap();
        assert_eq!(err["code"], json!("bad_inputs"), "{err}");
        assert!(
            err["message"].as_str().unwrap_or("").contains("compact"),
            "{err}"
        );

        client.cancel().await.unwrap();
    });
}

#[test]
fn save_compact_matches_across_library_repl_and_mcp() {
    let commands = vec![
        r#"{"command":"open","game":"pong","seed":1}"#.to_string(),
        r#"{"command":"step","session":"s1","ticks":120,"inputs":{"players":[{"axis":[0,1]}]}}"#
            .to_string(),
        r#"{"command":"save","session":"s1","path":"pretty.json"}"#.to_string(),
        r#"{"command":"save","session":"s1","path":"compact.json","compact":true}"#.to_string(),
        r#"{"command":"save","session":"s1","path":"false-compact.json","compact":false}"#
            .to_string(),
        r#"{"command":"save","session":"s1","path":"null-compact.json","compact":null}"#
            .to_string(),
        r#"{"command":"verify","path":"compact.json"}"#.to_string(),
        r#"{"command":"load","path":"compact.json","tick":60}"#.to_string(),
        r#"{"command":"verify","path":"pretty.json"}"#.to_string(),
    ];
    let roots = [scratch("lib"), scratch("repl"), scratch("mcp")];
    let lib = through_library(&roots[0].0, &commands);
    let rep = through_repl(&roots[1].0, &commands);
    let mcp = through_mcp(&roots[2].0, &commands);

    for i in 0..commands.len() {
        let l = relative(lib[i].clone(), &roots[0].0.display().to_string());
        let r = relative(rep[i].clone(), &roots[1].0.display().to_string());
        let m = relative(mcp[i].clone(), &roots[2].0.display().to_string());
        assert_eq!(as_repl(&l), r, "library vs repl at {i}");
        assert_eq!(l, m, "library vs mcp at {i}");
    }

    assert_eq!(lib[6]["ok"], json!(true));
    assert_eq!(lib[8]["ok"], json!(true));

    let lib_compact = std::fs::read_to_string(roots[0].0.join("compact.json")).unwrap();
    let lib_pretty = std::fs::read_to_string(roots[0].0.join("pretty.json")).unwrap();
    assert!(!lib_compact.contains('\n') && !lib_compact.contains('\r'));
    assert!(lib_pretty.contains('\n'));
    assert!(lib_compact.len() < lib_pretty.len());

    for root in &roots {
        let compact_text = std::fs::read_to_string(root.0.join("compact.json")).unwrap();
        let pretty_text = std::fs::read_to_string(root.0.join("pretty.json")).unwrap();
        let false_text = std::fs::read_to_string(root.0.join("false-compact.json")).unwrap();
        let null_text = std::fs::read_to_string(root.0.join("null-compact.json")).unwrap();
        assert_eq!(compact_text, lib_compact);
        assert_eq!(pretty_text, lib_pretty);
        assert_eq!(false_text, lib_pretty);
        assert_eq!(null_text, lib_pretty);
    }
}
