//! When sign-in fails after the server issues device credentials (whether reading limits or saving
//! credentials locally fails), `HttpBackend::register` and `HttpBackend::join` make a best-effort
//! `DELETE /v1/devices/<device>` with those new credentials and still return the original error.

use cloud_http::{AUTH_SLOT, HttpBackend};
use cloud_saves::CloudError;
use game::save::{MemoryStore, SaveStore};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
struct RecordedRequest {
    method: String,
    path: String,
    auth: Option<String>,
}

#[derive(Clone, Copy)]
enum DeleteBehavior {
    Ok,
    Status(u16),
    CloseConnection,
}

#[derive(Clone)]
struct MockConfig {
    device: String,
    token: String,
    limits_status: u16,
    delete_behavior: DeleteBehavior,
    expected_code: Option<String>,
}

impl MockConfig {
    fn new(device: &str, token: &str) -> Self {
        Self {
            device: device.to_owned(),
            token: token.to_owned(),
            limits_status: 200,
            delete_behavior: DeleteBehavior::Ok,
            expected_code: None,
        }
    }
}

struct MockServer {
    url: String,
    requests: Arc<Mutex<Vec<RecordedRequest>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl MockServer {
    fn start(config: MockConfig) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock server");
        listener
            .set_nonblocking(true)
            .expect("set mock server nonblocking");
        let url = format!("http://{}", listener.local_addr().expect("mock local addr"));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let shared_requests = Arc::clone(&requests);
        let stop_flag = Arc::clone(&stop);
        let thread = std::thread::spawn(move || {
            while !stop_flag.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                        let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
                        handle_connection(stream, &config, &shared_requests);
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(1));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            url,
            requests,
            stop,
            thread: Some(thread),
        }
    }

    fn requests(&self) -> Vec<RecordedRequest> {
        self.requests
            .lock()
            .expect("lock recorded requests")
            .clone()
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn handle_connection(
    mut stream: TcpStream,
    config: &MockConfig,
    requests: &Mutex<Vec<RecordedRequest>>,
) {
    let Ok(cloned) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(cloned);
    let mut line = String::new();
    if reader.read_line(&mut line).unwrap_or(0) == 0 {
        return;
    }
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("").to_owned();
    let path = parts.next().unwrap_or("").to_owned();

    let mut headers = BTreeMap::new();
    loop {
        let mut header_line = String::new();
        if reader.read_line(&mut header_line).unwrap_or(0) == 0 {
            return;
        }
        let trimmed = header_line.trim_end();
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, value)) = trimmed.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
        }
    }
    let content_len: usize = headers
        .get("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut body = vec![0u8; content_len];
    if content_len > 0 && reader.read_exact(&mut body).is_err() {
        return;
    }

    let auth = headers.get("authorization").cloned();
    requests
        .lock()
        .expect("lock recorded requests")
        .push(RecordedRequest {
            method: method.clone(),
            path: path.clone(),
            auth: auth.clone(),
        });

    let response = dispatch(&method, &path, auth.as_deref(), &body, config);
    let Some((status, content_type, reply_body)) = response else {
        // Close the socket abruptly without sending a response.
        return;
    };
    let mut head = format!(
        "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n",
        reply_body.len()
    );
    if let Some(ct) = content_type {
        head.push_str(&format!("Content-Type: {ct}\r\n"));
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&reply_body);
}

fn json_reply(status: u16, value: Value) -> Option<(u16, Option<&'static str>, Vec<u8>)> {
    Some((
        status,
        Some("application/json"),
        value.to_string().into_bytes(),
    ))
}

fn dispatch(
    method: &str,
    path: &str,
    auth: Option<&str>,
    body: &[u8],
    config: &MockConfig,
) -> Option<(u16, Option<&'static str>, Vec<u8>)> {
    let expected_auth = format!("Bearer {}", config.token);
    match (method, path) {
        ("POST", "/v1/players") => json_reply(
            200,
            json!({
                "player": "player-1",
                "device": config.device,
                "token": config.token,
            }),
        ),
        ("POST", "/v1/devices") => {
            let parsed: Value = serde_json::from_slice(body).unwrap_or_default();
            let matches_code = config
                .expected_code
                .as_deref()
                .is_some_and(|code| parsed["code"].as_str() == Some(code));
            if matches_code {
                json_reply(
                    200,
                    json!({
                        "player": "player-1",
                        "device": config.device,
                        "token": config.token,
                    }),
                )
            } else {
                json_reply(401, json!({ "error": "bad_code" }))
            }
        }
        ("GET", "/v1/limits") => {
            if config.limits_status != 200 {
                return json_reply(config.limits_status, json!({ "error": "limits_down" }));
            }
            if auth != Some(expected_auth.as_str()) {
                return json_reply(401, json!({ "error": "unauthorized" }));
            }
            json_reply(200, json!({ "max_bytes": 4096, "max_slots": 8 }))
        }
        ("DELETE", p) if p.starts_with("/v1/devices/") => {
            if auth != Some(expected_auth.as_str()) {
                return json_reply(401, json!({ "error": "unauthorized" }));
            }
            match config.delete_behavior {
                DeleteBehavior::Ok => Some((204, None, Vec::new())),
                DeleteBehavior::Status(code) => {
                    json_reply(code, json!({ "error": "delete_failed" }))
                }
                DeleteBehavior::CloseConnection => None,
            }
        }
        _ => json_reply(404, json!({ "error": "not_found" })),
    }
}

struct FailingStore {
    inner: MemoryStore,
    write_error: Option<String>,
}

impl FailingStore {
    fn failing_writes(message: &str) -> Self {
        Self {
            inner: MemoryStore::default(),
            write_error: Some(message.to_owned()),
        }
    }
}

impl SaveStore for FailingStore {
    fn read(&self, slot: &str) -> Result<Option<String>, String> {
        self.inner.read(slot)
    }

    fn write(&mut self, slot: &str, text: &str) -> Result<(), String> {
        if let Some(err) = &self.write_error {
            return Err(err.clone());
        }
        self.inner.write(slot, text)
    }

    fn remove(&mut self, slot: &str) -> Result<bool, String> {
        self.inner.remove(slot)
    }

    fn slots(&self) -> Result<Vec<String>, String> {
        self.inner.slots()
    }
}

#[test]
fn register_revokes_new_device_when_store_write_fails() {
    let server = MockServer::start(MockConfig::new("dev-reg-1", "tok-reg-1"));
    let mut store = FailingStore::failing_writes("disk full");

    let err = HttpBackend::register(&server.url, &mut store)
        .err()
        .expect("register must fail when store.write fails");

    assert!(
        matches!(&err, CloudError::Other(msg) if msg == "disk full"),
        "expected original store error, got {err:?}"
    );
    assert_eq!(store.read(AUTH_SLOT).unwrap(), None);

    let requests = server.requests();
    assert_eq!(
        requests,
        vec![
            RecordedRequest {
                method: "POST".into(),
                path: "/v1/players".into(),
                auth: None,
            },
            RecordedRequest {
                method: "GET".into(),
                path: "/v1/limits".into(),
                auth: Some("Bearer tok-reg-1".into()),
            },
            RecordedRequest {
                method: "DELETE".into(),
                path: "/v1/devices/dev-reg-1".into(),
                auth: Some("Bearer tok-reg-1".into()),
            },
        ]
    );
}

#[test]
fn join_revokes_new_device_when_store_write_fails() {
    let mut cfg = MockConfig::new("dev-join-2", "tok-join-2");
    cfg.expected_code = Some("ABC-123".into());
    let server = MockServer::start(cfg);
    let mut store = FailingStore::failing_writes("permission denied");

    let err = HttpBackend::join(&server.url, " ABC-123 ", &mut store)
        .err()
        .expect("join must fail when store.write fails");

    assert!(
        matches!(&err, CloudError::Other(msg) if msg == "permission denied"),
        "expected original store error, got {err:?}"
    );
    assert_eq!(store.read(AUTH_SLOT).unwrap(), None);

    let requests = server.requests();
    assert_eq!(
        requests,
        vec![
            RecordedRequest {
                method: "POST".into(),
                path: "/v1/devices".into(),
                auth: None,
            },
            RecordedRequest {
                method: "GET".into(),
                path: "/v1/limits".into(),
                auth: Some("Bearer tok-join-2".into()),
            },
            RecordedRequest {
                method: "DELETE".into(),
                path: "/v1/devices/dev-join-2".into(),
                auth: Some("Bearer tok-join-2".into()),
            },
        ]
    );
}

#[test]
fn register_revokes_new_device_when_connect_limits_check_fails() {
    let mut cfg = MockConfig::new("dev-limits-3", "tok-limits-3");
    cfg.limits_status = 503;
    let server = MockServer::start(cfg);
    let mut store = MemoryStore::default();

    let err = HttpBackend::register(&server.url, &mut store)
        .err()
        .expect("register must fail when GET /v1/limits returns 503");

    assert!(
        matches!(&err, CloudError::Unavailable(msg) if msg.contains("503")),
        "expected Unavailable(503) connect error, got {err:?}"
    );
    assert_eq!(store.read(AUTH_SLOT).unwrap(), None);

    let requests = server.requests();
    assert_eq!(
        requests,
        vec![
            RecordedRequest {
                method: "POST".into(),
                path: "/v1/players".into(),
                auth: None,
            },
            RecordedRequest {
                method: "GET".into(),
                path: "/v1/limits".into(),
                auth: Some("Bearer tok-limits-3".into()),
            },
            RecordedRequest {
                method: "DELETE".into(),
                path: "/v1/devices/dev-limits-3".into(),
                auth: Some("Bearer tok-limits-3".into()),
            },
        ]
    );
}

#[test]
fn join_revokes_new_device_when_connect_limits_check_fails() {
    let mut cfg = MockConfig::new("dev-join-limits-4", "tok-join-limits-4");
    cfg.expected_code = Some("JOIN-503".into());
    cfg.limits_status = 503;
    let server = MockServer::start(cfg);
    let mut store = MemoryStore::default();

    let err = HttpBackend::join(&server.url, " JOIN-503 ", &mut store)
        .err()
        .expect("join must fail when GET /v1/limits returns 503");

    assert!(
        matches!(&err, CloudError::Unavailable(msg) if msg.contains("503")),
        "expected Unavailable(503) connect error, got {err:?}"
    );
    assert_eq!(store.read(AUTH_SLOT).unwrap(), None);

    let requests = server.requests();
    assert_eq!(
        requests,
        vec![
            RecordedRequest {
                method: "POST".into(),
                path: "/v1/devices".into(),
                auth: None,
            },
            RecordedRequest {
                method: "GET".into(),
                path: "/v1/limits".into(),
                auth: Some("Bearer tok-join-limits-4".into()),
            },
            RecordedRequest {
                method: "DELETE".into(),
                path: "/v1/devices/dev-join-limits-4".into(),
                auth: Some("Bearer tok-join-limits-4".into()),
            },
        ]
    );
}

#[test]
fn cleanup_failure_never_masks_the_original_connect_error() {
    // Case 1: server returns 503 on GET /v1/limits and 500 on cleanup DELETE.
    let mut cfg_500 = MockConfig::new("dev-conn-500", "tok-conn-500");
    cfg_500.limits_status = 503;
    cfg_500.delete_behavior = DeleteBehavior::Status(500);
    let server_500 = MockServer::start(cfg_500);
    let mut store_500 = MemoryStore::default();

    let err_500 = HttpBackend::register(&server_500.url, &mut store_500)
        .err()
        .expect("register must fail when GET /v1/limits returns 503");
    assert!(
        matches!(&err_500, CloudError::Unavailable(msg) if msg.contains("503")),
        "cleanup 500 must not mask original 503 connect error, got {err_500:?}"
    );
    assert_eq!(store_500.read(AUTH_SLOT).unwrap(), None);
    assert!(
        server_500.requests().iter().any(|r| {
            r.method == "DELETE"
                && r.path == "/v1/devices/dev-conn-500"
                && r.auth.as_deref() == Some("Bearer tok-conn-500")
        }),
        "expected authenticated cleanup DELETE attempt on 500 server"
    );

    // Case 2: server returns 503 on GET /v1/limits and drops connection on cleanup DELETE.
    let mut cfg_drop = MockConfig::new("dev-conn-drop", "tok-conn-drop");
    cfg_drop.limits_status = 503;
    cfg_drop.delete_behavior = DeleteBehavior::CloseConnection;
    let server_drop = MockServer::start(cfg_drop);
    let mut store_drop = MemoryStore::default();

    let err_drop = HttpBackend::register(&server_drop.url, &mut store_drop)
        .err()
        .expect("register must fail when GET /v1/limits returns 503");
    assert!(
        matches!(&err_drop, CloudError::Unavailable(msg) if msg.contains("503")),
        "cleanup connection drop must not mask original 503 connect error, got {err_drop:?}"
    );
    assert_eq!(store_drop.read(AUTH_SLOT).unwrap(), None);
    assert!(
        server_drop.requests().iter().any(|r| {
            r.method == "DELETE"
                && r.path == "/v1/devices/dev-conn-drop"
                && r.auth.as_deref() == Some("Bearer tok-conn-drop")
        }),
        "expected authenticated cleanup DELETE attempt on drop server"
    );
}

#[test]
fn cleanup_failure_never_masks_the_original_store_error() {
    // Case 1: server returns 500 on cleanup DELETE.
    let mut cfg_500 = MockConfig::new("dev-err-500", "tok-err-500");
    cfg_500.delete_behavior = DeleteBehavior::Status(500);
    let server_500 = MockServer::start(cfg_500);
    let mut store_500 = FailingStore::failing_writes("store failed on 500");

    let err_500 = HttpBackend::register(&server_500.url, &mut store_500)
        .err()
        .expect("register must fail");
    assert!(
        matches!(&err_500, CloudError::Other(msg) if msg == "store failed on 500"),
        "cleanup 500 must not mask original store error, got {err_500:?}"
    );
    assert!(
        server_500.requests().iter().any(|r| {
            r.method == "DELETE"
                && r.path == "/v1/devices/dev-err-500"
                && r.auth.as_deref() == Some("Bearer tok-err-500")
        }),
        "expected authenticated cleanup DELETE attempt on 500 server"
    );

    // Case 2: server closes connection abruptly on cleanup DELETE.
    let mut cfg_drop = MockConfig::new("dev-err-drop", "tok-err-drop");
    cfg_drop.delete_behavior = DeleteBehavior::CloseConnection;
    let server_drop = MockServer::start(cfg_drop);
    let mut store_drop = FailingStore::failing_writes("store failed on drop");

    let err_drop = HttpBackend::register(&server_drop.url, &mut store_drop)
        .err()
        .expect("register must fail");
    assert!(
        matches!(&err_drop, CloudError::Other(msg) if msg == "store failed on drop"),
        "cleanup connection drop must not mask original store error, got {err_drop:?}"
    );
    assert!(
        server_drop.requests().iter().any(|r| {
            r.method == "DELETE"
                && r.path == "/v1/devices/dev-err-drop"
                && r.auth.as_deref() == Some("Bearer tok-err-drop")
        }),
        "expected authenticated cleanup DELETE attempt on drop server"
    );

    // Case 3: non-plain device name fails validation during cleanup without masking store error.
    let server_bad_id = MockServer::start(MockConfig::new("../evil", "tok-evil"));
    let mut store_bad_id = FailingStore::failing_writes("store failed on bad id");

    let err_bad_id = HttpBackend::register(&server_bad_id.url, &mut store_bad_id)
        .err()
        .expect("register must fail");
    assert!(
        matches!(&err_bad_id, CloudError::Other(msg) if msg == "store failed on bad id"),
        "non-plain device cleanup rejection must not mask store error, got {err_bad_id:?}"
    );
    assert!(
        !server_bad_id
            .requests()
            .iter()
            .any(|r| r.method == "DELETE"),
        "must not send DELETE for a non-plain device name"
    );
}

#[test]
fn successful_sign_in_sends_no_delete() {
    let mut cfg = MockConfig::new("dev-ok-1", "tok-ok-1");
    cfg.expected_code = Some("XYZ-789".into());
    let server = MockServer::start(cfg);
    let mut reg_store = MemoryStore::default();
    let mut join_store = MemoryStore::default();

    let reg = HttpBackend::register(&server.url, &mut reg_store).expect("register succeeds");
    assert_eq!(reg.credentials().device, "dev-ok-1");
    assert!(reg_store.read(AUTH_SLOT).unwrap().is_some());

    let joined = HttpBackend::join(&server.url, "XYZ-789", &mut join_store).expect("join succeeds");
    assert_eq!(joined.credentials().device, "dev-ok-1");
    assert!(join_store.read(AUTH_SLOT).unwrap().is_some());

    assert!(
        !server.requests().iter().any(|r| r.method == "DELETE"),
        "successful sign-in must never send DELETE: {:?}",
        server.requests()
    );
}
