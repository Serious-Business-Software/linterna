use serde_json::Value;
use std::io::Write;
use std::process::{Command, Stdio};

#[test]
fn repl_answers_a_non_utf8_line_and_keeps_going() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_linterna"))
        .arg("repl")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"{\"command\": \"ga\xffmes\"}\n").unwrap();
    stdin.write_all(b"{\"command\": \"games\"}\n").unwrap();
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let lines: Vec<Value> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(lines[0]["ok"], false);
    assert_eq!(lines[0]["error"]["code"], "bad_inputs");
    let message = lines[0]["error"]["message"].as_str().unwrap();
    assert!(message.contains("UTF-8"), "{message}");
    assert_eq!(lines[1]["ok"], true);
    assert_eq!(lines[1]["games"][0]["name"], "pong");
}
