//! The HTTP backend ignores proxy environment variables and connects directly.

mod support;

use cloud_http::{Credentials, HttpBackend};
use cloud_saves::{CloudBackend, CloudError};
use game::save::MemoryStore;
use std::net::TcpListener;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;
use support::{FakeServer, TOKEN};

const CHILD_MODE: &str = "LINTERNA_HTTP_PROXY_CHILD_MODE";
const TEST_NAME: &str = "http_proxy::proxy_environment_variables_are_ignored";

fn creds() -> Credentials {
    Credentials {
        player: "p1".into(),
        device: "d1".into(),
        token: TOKEN.into(),
    }
}

/// In a child run, exercises direct HTTP/HTTPS calls under the selected proxy env vars.
fn child() -> bool {
    let Ok(mode) = std::env::var(CHILD_MODE) else {
        return false;
    };
    if !std::env::args().any(|arg| arg == TEST_NAME) {
        return false;
    }
    match mode.as_str() {
        "all" => {
            let server = FakeServer::start(None, None);
            let mut backend =
                HttpBackend::connect(&server.url, creds()).expect("connect ignores ALL_PROXY");
            assert!(
                backend
                    .list("test")
                    .expect("list ignores ALL_PROXY")
                    .is_empty()
            );
            let mut store = MemoryStore::default();
            let mut reg =
                HttpBackend::register(&server.url, &mut store).expect("register ignores ALL_PROXY");
            assert!(
                reg.list("test")
                    .expect("registered list ignores ALL_PROXY")
                    .is_empty()
            );
        }
        "http" => {
            let server = FakeServer::start(None, None);
            let mut backend =
                HttpBackend::connect(&server.url, creds()).expect("connect ignores HTTP_PROXY");
            assert!(
                backend
                    .list("test")
                    .expect("list ignores HTTP_PROXY")
                    .is_empty()
            );
        }
        "https" => {
            // Bind and drop a local port so a direct https:// connection fails fast with Unavailable,
            // without ever contacting the HTTPS_PROXY listener.
            let closed = TcpListener::bind("127.0.0.1:0").unwrap();
            let port = closed.local_addr().unwrap().port();
            drop(closed);
            let url = format!("https://127.0.0.1:{port}");
            let err = HttpBackend::connect(&url, creds())
                .err()
                .expect("closed https port must fail");
            assert!(
                matches!(err, CloudError::Unavailable(_)),
                "expected Unavailable on closed port, got {err:?}"
            );
        }
        other => panic!("unknown child mode: {other}"),
    }
    println!("proxy settings ignored: {mode}");
    true
}

fn run_child(mode: &str, vars: &[&str]) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let proxy = format!("http://{}", listener.local_addr().unwrap());
    let accepted = Arc::new(AtomicUsize::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let (hits, stop_flag) = (accepted.clone(), stop.clone());
    let thread = std::thread::spawn(move || {
        while !stop_flag.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((stream, _)) => {
                    hits.fetch_add(1, Ordering::Relaxed);
                    drop(stream);
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(_) => break,
            }
        }
    });
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args(["--exact", TEST_NAME, "--nocapture", "--test-threads=1"])
        .env(CHILD_MODE, mode);
    for k in [
        "ALL_PROXY",
        "all_proxy",
        "HTTP_PROXY",
        "http_proxy",
        "HTTPS_PROXY",
        "https_proxy",
        "NO_PROXY",
        "no_proxy",
    ] {
        cmd.env_remove(k);
    }
    for k in vars {
        cmd.env(k, &proxy);
    }
    let out = cmd.output().unwrap();
    stop.store(true, Ordering::Relaxed);
    thread.join().unwrap();
    let seen = accepted.load(Ordering::Relaxed);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let expected = format!("proxy settings ignored: {mode}");
    assert!(
        out.status.success() && stdout.contains(&expected),
        "mode {mode} failed with proxy {proxy}:\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert_eq!(seen, 0, "mode {mode} contacted proxy endpoint {proxy}");
}

#[test]
fn proxy_environment_variables_are_ignored() {
    if child() {
        return;
    }
    run_child("all", &["ALL_PROXY", "all_proxy"]);
    run_child("http", &["HTTP_PROXY", "http_proxy"]);
    run_child("https", &["HTTPS_PROXY", "https_proxy"]);
}
