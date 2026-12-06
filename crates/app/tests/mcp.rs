use rmcp::model::{CallToolRequestParams, CallToolResult};
use rmcp::service::RunningService;
use rmcp::transport::TokioChildProcess;
use rmcp::{RoleClient, ServiceExt};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::process::Stdio;
use std::time::Duration;

type Session = RunningService<RoleClient, ()>;

/// Runs `body` against a fresh `linterna mcp` child. Each body ends with `client.cancel()`, which closes the child's
/// stdin and waits for it to exit (killing it only if it does not).
fn with_server<F: Future<Output = ()>>(body: impl FnOnce(Session) -> F) {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut cmd = tokio::process::Command::new(env!("CARGO_BIN_EXE_linterna"));
        cmd.arg("mcp");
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
fn lists_one_tool_per_command() {
    with_server(|client| async move {
        let tools = client.peer().list_all_tools().await.unwrap();
        let mut names: Vec<&str> = tools.iter().map(|t| t.name.as_ref()).collect();
        names.sort_unstable();
        let mut expected = agent::parse::COMMAND_NAMES.to_vec();
        expected.sort_unstable();
        assert_eq!(names, expected);
        for tool in &tools {
            assert_eq!(tool.input_schema["type"], "object", "{}", tool.name);
            assert!(
                tool.description.as_ref().is_some_and(|d| !d.is_empty()),
                "{}",
                tool.name
            );
            assert!(
                !tool.input_schema["properties"]
                    .as_object()
                    .unwrap()
                    .contains_key("command")
            );
            let output = tool.output_schema.as_ref().expect("an output schema");
            assert_eq!(output["type"], "object", "{}", tool.name);
            assert!(
                output["properties"].get("response").is_some(),
                "{}",
                tool.name
            );
        }
        let step = tools.iter().find(|t| t.name == "step").unwrap();
        assert_eq!(step.input_schema["required"], json!(["session", "ticks"]));
        assert_eq!(
            step.output_schema.as_ref().unwrap()["properties"]["response"]["const"],
            "stepped"
        );
        client.cancel().await.unwrap();
    });
}

#[test]
fn open_step_state_over_mcp() {
    with_server(|client| async move {
        let sets = ["/p1=\"bot\"", "/p2=\"bot\""];
        let opened = call(
            &client,
            "open",
            json!({"game": "pong", "seed": 1, "sets": sets}),
        )
        .await;
        let text = opened.content[0].as_text().unwrap().text.clone();
        assert!(text.starts_with("s1 at tick 0, hash "), "{text}");
        let stepped = ok(&client, "step", json!({"session": "s1", "ticks": 3600})).await;
        assert_eq!(stepped["response"], "stepped");
        assert_eq!(stepped["tick"], 3600);
        assert_eq!(stepped["hash"], "125a5681757a3348");
        let state = ok(
            &client,
            "state",
            json!({"session": "s1", "pointer": "/scores"}),
        )
        .await;
        assert_eq!(state["response"], "state");
        assert_eq!(state["tick"], 3600);
        assert!(state["value"].is_array(), "{state}");
        let missing = call(&client, "hash", json!({"session": "s9"})).await;
        assert_eq!(missing.is_error, Some(true));
        let error = missing.structured_content.unwrap();
        assert_eq!(error["code"], "unknown_session");
        assert_eq!(error["valid"], json!(["s1"]));
        client.cancel().await.unwrap();
    });
}

#[test]
fn concurrent_steps_on_one_session_serialize() {
    with_server(|client| async move {
        let a = open_bots(&client).await;
        let b = open_bots(&client).await;
        let step = || ok(&client, "step", json!({"session": a, "ticks": 1000}));
        let (first, second) = tokio::join!(step(), step());
        let mut ticks = [first["tick"].as_u64(), second["tick"].as_u64()];
        ticks.sort_unstable();
        assert_eq!(ticks, [Some(1000), Some(2000)]);
        let together = ok(&client, "hash", json!({"session": a})).await;
        assert_eq!(together["tick"], 2000);
        let sequential = ok(&client, "step", json!({"session": b, "ticks": 2000})).await;
        assert_eq!(together["hash"], sequential["hash"]);
        client.cancel().await.unwrap();
    });
}

#[test]
fn mcp_stdout_is_only_json_rpc() {
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_linterna"))
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // If the server never answers, end it (by the PID recorded here) so the test fails instead of hanging.
    let pid = child.id().to_string();
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let watched = done.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(60));
        if !watched.load(std::sync::atomic::Ordering::SeqCst) {
            let _ = std::process::Command::new("kill").arg(&pid).status();
        }
    });
    let mut stdin = child.stdin.take();
    let init = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2025-06-18", "capabilities": {},
        "clientInfo": {"name": "test", "version": "0"}}});
    let messages = [
        init,
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
            "params": {"name": "step", "arguments": {"session": "s9", "ticks": 1}}}),
    ];
    let input = stdin.as_mut().unwrap();
    for m in &messages {
        writeln!(input, "{m}").unwrap();
    }
    input.flush().unwrap();
    let mut lines = Vec::new();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    loop {
        let mut line = String::new();
        if stdout.read_line(&mut line).unwrap() == 0 {
            break;
        }
        let message: Value = serde_json::from_str(&line)
            .unwrap_or_else(|e| panic!("stdout line is not JSON ({e}): {line:?}"));
        assert_eq!(message["jsonrpc"], "2.0", "{line}");
        if message["id"] == 3 {
            // Closing stdin ends the session; the server must then exit by itself.
            stdin = None;
        }
        lines.push(message);
    }
    let status = child.wait().unwrap();
    done.store(true, std::sync::atomic::Ordering::SeqCst);
    assert!(
        stdin.is_none(),
        "stdout closed before the call was answered"
    );
    assert!(status.success(), "{status}");
    let answer = lines
        .iter()
        .find(|m| m["id"] == 3)
        .expect("an answer to the call");
    assert_eq!(answer["result"]["isError"], true, "{answer}");
    assert_eq!(
        answer["result"]["structuredContent"]["code"],
        "unknown_session"
    );
    let list = lines
        .iter()
        .find(|m| m["id"] == 2)
        .expect("an answer to tools/list");
    assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 13);
}
