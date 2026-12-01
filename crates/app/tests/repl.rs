use serde_json::Value;
use std::io::Write;
use std::process::{Command, Stdio};

/// Feeds `lines` to `linterna repl` and returns each JSON line it printed.
fn repl(lines: &[&str]) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_linterna"))
        .arg("repl")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for line in lines {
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

#[test]
fn repl_runs_a_session() {
    let out = repl(&[
        r#"{"command": "open", "game": "pong", "seed": 1, "sets": ["/p1=\"bot\"", "/p2=\"bot\""]}"#,
        r#"{"command": "fly"}"#,
        r#"{"command": "step", "session": "s1", "ticks": 3600}"#,
        r#"{"command": "hash", "session": "s1"}"#,
        r#"{"command": "close", "session": "s1"}"#,
    ]);
    assert_eq!(out.len(), 5, "{out:?}");
    assert_eq!(out[0]["ok"], true, "{}", out[0]);
    assert_eq!(out[0]["session"], "s1");
    assert_eq!(out[1]["ok"], false, "{}", out[1]);
    assert_eq!(out[1]["error"]["code"], "bad_inputs");
    assert_eq!(out[2]["ok"], true, "{}", out[2]);
    assert_eq!(out[3]["ok"], true, "{}", out[3]);
    assert_eq!(out[3]["tick"], 3600);
    assert_eq!(out[3]["hash"], "125a5681757a3348");
    assert_eq!(out[4]["ok"], true, "{}", out[4]);
    assert_eq!(out[4]["response"], "closed");
}

#[test]
fn repl_answers_errors_and_keeps_going_until_eof() {
    let out = repl(&[
        "not json",
        "",
        r#"{"command": "hash", "session": "s9"}"#,
        r#"{"command": "games"}"#,
    ]);
    assert_eq!(out.len(), 3, "{out:?}");
    assert_eq!(out[0]["ok"], false);
    assert_eq!(out[0]["error"]["code"], "bad_inputs");
    assert_eq!(out[1]["ok"], false);
    assert_eq!(out[1]["error"]["code"], "unknown_session");
    assert_eq!(out[2]["ok"], true);
    assert_eq!(out[2]["games"][0]["name"], "pong");
}
