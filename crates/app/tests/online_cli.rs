//! OP-7: `linterna netplay-server` and `linterna online --headless`: two processes play Pong through the development
//! relay and print the same confirmed hash (done items 2 and 4).

use std::io::{BufRead, BufReader};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

const DEADLINE: Duration = Duration::from_secs(45);

/// Children killed when the test ends, passed or not.
struct Children(Vec<Child>);

impl Drop for Children {
    fn drop(&mut self) {
        for child in &mut self.0 {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn linterna(args: &[&str]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_linterna"));
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd
}

/// Every stdout line of `out`, delivered on a channel so a test can wait with a deadline.
fn lines(out: ChildStdout) -> Receiver<String> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                return;
            }
        }
    });
    rx
}

fn json_line(rx: &Receiver<String>, key: &str) -> serde_json::Value {
    loop {
        let line = rx
            .recv_timeout(DEADLINE)
            .unwrap_or_else(|_| panic!("no line with {key:?} within {DEADLINE:?}"));
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&line)
            && value.get(key).is_some()
        {
            return value;
        }
    }
}

#[test]
fn two_headless_processes_agree_through_the_development_relay() {
    let mut children = Children(Vec::new());
    let mut server = linterna(&["netplay-server", "--port", "0"])
        .spawn()
        .unwrap();
    let server_out = lines(server.stdout.take().unwrap());
    children.0.push(server);
    let relay = json_line(&server_out, "listening")["listening"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(relay.starts_with("ws://127.0.0.1:"), "{relay}");
    let common = [
        "--relay",
        &relay,
        "--headless",
        "--ticks",
        "180",
        "--script",
        "7",
    ];
    let mut host =
        linterna(&[&["online", "pong", "--host", "--name", "Ada"][..], &common].concat())
            .spawn()
            .unwrap();
    let host_out = lines(host.stdout.take().unwrap());
    children.0.push(host);
    let code = json_line(&host_out, "code")["code"]
        .as_str()
        .unwrap()
        .to_lowercase();
    let mut guest = linterna(
        &[
            &["online", "pong", "--join", &code, "--name", "Grace"][..],
            &common,
        ]
        .concat(),
    )
    .spawn()
    .unwrap();
    let guest_out = lines(guest.stdout.take().unwrap());
    children.0.push(guest);
    let h = json_line(&host_out, "hash");
    let g = json_line(&guest_out, "hash");
    assert_eq!(h["tick"], 180);
    assert_eq!(
        h, g,
        "both processes print the same confirmed hash after tick 180"
    );
}

#[test]
fn arguments_are_checked_before_connecting() {
    let unknown = linterna(&[
        "online",
        "lantern",
        "--relay",
        "ws://127.0.0.1:9",
        "--host",
        "--headless",
    ])
    .output()
    .unwrap();
    assert!(!unknown.status.success());
    let err = String::from_utf8_lossy(&unknown.stderr);
    assert!(err.contains("does not play online"), "{err}");
    let both = linterna(&[
        "online", "pong", "--relay", "ws://x", "--host", "--join", "ABCDEF",
    ])
    .output()
    .unwrap();
    assert!(!both.status.success());
    assert!(String::from_utf8_lossy(&both.stderr).contains("--join"));
    let bad_code = linterna(&[
        "online",
        "pong",
        "--relay",
        "ws://127.0.0.1:9",
        "--join",
        "../x",
        "--headless",
    ])
    .output()
    .unwrap();
    assert!(!bad_code.status.success());
    assert!(String::from_utf8_lossy(&bad_code.stderr).contains("code"));
}
