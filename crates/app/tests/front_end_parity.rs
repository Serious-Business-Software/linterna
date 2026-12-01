use agent::{Engine, NoProgress, parse_command};
use rmcp::model::CallToolRequestParams;
use rmcp::transport::TokioChildProcess;
use rmcp::{RoleClient, ServiceExt};
use serde_json::Value;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// A scratch directory that is removed with everything in it when dropped, even if the test panics.
struct ScratchDir(PathBuf);

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(name: &str) -> ScratchDir {
    let dir = std::env::temp_dir().join(format!("linterna-parity-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    ScratchDir(dir.canonicalize().unwrap())
}

/// One example from the guide: a command, and the response the guide shows for it, if it shows one in full.
struct Example {
    command: Value,
    shown: Option<Value>,
}

/// The guide's examples, in order: every ```json block holding a command, each paired with the ```json block holding
/// a response that follows it.
fn guide_examples() -> Vec<Example> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/AGENT-INTERFACE.md");
    let guide = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("the agent guide {} cannot be read: {e}", path.display()));
    let mut examples: Vec<Example> = Vec::new();
    let mut lines = guide.lines();
    while let Some(line) = lines.next() {
        if line.trim() != "```json" {
            continue;
        }
        let block: Vec<&str> = lines.by_ref().take_while(|l| l.trim() != "```").collect();
        let value: Value = serde_json::from_str(&block.join("\n")).unwrap_or_else(|e| {
            panic!("a json block in the guide does not parse ({e}): {block:?}")
        });
        if value.get("command").is_some() {
            examples.push(Example {
                command: value,
                shown: None,
            });
        } else if value.get("response").is_some() {
            let last = examples.last_mut().expect("a response follows a command");
            assert!(last.shown.is_none(), "two responses for {}", last.command);
            last.shown = Some(value);
        }
    }
    examples
}

/// `value` with every string that starts with `root` rewritten to start with `<root>` instead.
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

/// A library answer as the REPL prints it: with `"ok": true` added, unless the response has its own `ok` (`verify`).
fn as_repl(answer: &Value) -> Value {
    let mut out = answer.clone();
    let map = out.as_object_mut().unwrap();
    map.entry("ok").or_insert(Value::Bool(true));
    out
}

fn through_library(root: &Path, commands: &[String]) -> Vec<Value> {
    let mut engine = Engine::with_root(app::registry::agent_registry(), root).unwrap();
    let answer = |line: &String, engine: &mut Engine| {
        let response = parse_command(line)
            .and_then(|cmd| engine.execute(cmd, &NoProgress))
            .unwrap_or_else(|e| panic!("{line}: {e}"));
        serde_json::to_value(response).unwrap()
    };
    commands
        .iter()
        .map(|line| answer(line, &mut engine))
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
    let text = String::from_utf8(out.stdout).unwrap();
    let answers: Vec<Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    answers
}

fn through_mcp(root: &Path, commands: &[String]) -> Vec<Value> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut cmd = tokio::process::Command::new(env!("CARGO_BIN_EXE_linterna"));
        cmd.arg("mcp").arg("--root").arg(root);
        let transport = TokioChildProcess::new(cmd).unwrap();
        let client: rmcp::service::RunningService<RoleClient, ()> =
            ().serve(transport).await.unwrap();
        let mut answers = Vec::new();
        for line in commands {
            let Value::Object(mut args) = serde_json::from_str(line).unwrap() else {
                panic!("a command is an object: {line}");
            };
            let Some(Value::String(name)) = args.remove("command") else {
                panic!("a command names itself: {line}");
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
fn the_guide_has_an_example_for_every_command() {
    let examples = guide_examples();
    for name in agent::parse::COMMAND_NAMES {
        assert!(
            examples.iter().any(|e| e.command["command"] == name),
            "the guide has no example of {name}"
        );
    }
}

#[test]
fn the_guide_examples_answer_the_same_through_every_front_end() {
    let examples = guide_examples();
    let commands: Vec<String> = examples.iter().map(|e| e.command.to_string()).collect();
    let roots = [scratch("library"), scratch("repl"), scratch("mcp")];
    let library = through_library(&roots[0].0, &commands);
    let repl = through_repl(&roots[1].0, &commands);
    let mcp = through_mcp(&roots[2].0, &commands);
    assert_eq!(library.len(), commands.len());
    assert_eq!(repl.len(), commands.len(), "{repl:?}");
    for (i, example) in examples.iter().enumerate() {
        let answers = [&library[i], &repl[i], &mcp[i]];
        let [lib, rep, mc] =
            [0, 1, 2].map(|k| relative(answers[k].clone(), &roots[k].0.display().to_string()));
        let line = &commands[i];
        assert_eq!(as_repl(&lib), rep, "library and repl differ on {line}");
        assert_eq!(lib, mc, "library and mcp differ on {line}");
        if let Some(shown) = &example.shown {
            assert_eq!(&lib, shown, "the guide shows another answer for {line}");
        }
    }
}

#[test]
fn a_diverging_replay_verifies_false_through_every_front_end() {
    let roots = [
        scratch("bad-library"),
        scratch("bad-repl"),
        scratch("bad-mcp"),
    ];
    let open = r#"{"command": "open", "game": "pong", "seed": 1}"#.to_string();
    let step = r#"{"command": "step", "session": "s1", "ticks": 30}"#.to_string();
    let save = r#"{"command": "save", "session": "s1", "path": "bad.json"}"#.to_string();
    through_library(&roots[0].0, &[open, step, save]);
    let text = std::fs::read_to_string(roots[0].0.join("bad.json")).unwrap();
    let mut replay: Value = serde_json::from_str(&text).unwrap();
    replay["hashes"][10] = Value::String("0000000000000000".into());
    for root in &roots {
        std::fs::write(root.0.join("bad.json"), replay.to_string()).unwrap();
    }
    let verify = [r#"{"command": "verify", "path": "bad.json"}"#.to_string()];
    let expected =
        serde_json::json!({"response": "verified", "ok": false, "tick": 10, "what": "hash"});
    assert_eq!(
        through_library(&roots[0].0, &verify),
        vec![expected.clone()]
    );
    assert_eq!(through_repl(&roots[1].0, &verify), vec![expected.clone()]);
    assert_eq!(through_mcp(&roots[2].0, &verify), vec![expected]);
}
