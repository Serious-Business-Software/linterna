//! OP-8b: `linterna online` without `--headless` connects before it opens a window, so a malformed code or an
//! unreachable relay fails at once with no window (and these tests never open one).

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn online(args: &[&str]) -> (bool, String, Duration) {
    let started = Instant::now();
    let out = Command::new(env!("CARGO_BIN_EXE_linterna"))
        .arg("online")
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    (out.status.success(), err, started.elapsed())
}

#[test]
fn a_malformed_code_fails_before_any_window() {
    let (ok, err, took) = online(&["pong", "--relay", "ws://127.0.0.1:9", "--join", "../x"]);
    assert!(!ok);
    assert!(err.contains("code"), "{err}");
    assert!(!err.contains("--headless"), "the window path ran: {err}");
    assert!(took < Duration::from_secs(20));
}

#[test]
fn an_unreachable_relay_fails_before_any_window() {
    let (ok, err, took) = online(&["pong", "--relay", "ws://127.0.0.1:9", "--host"]);
    assert!(!ok);
    assert!(err.contains("cannot connect"), "{err}");
    assert!(took < Duration::from_secs(20));
}
