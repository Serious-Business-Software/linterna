//! An oversized HTTP response body on one slot fails only that slot as `TooLarge` instead of aborting the whole
//! sync run as `Unavailable`, while a genuine mid-body connection drop still counts as `Unavailable`.

mod support;

use cloud_http::{Credentials, HttpBackend};
use cloud_saves::{CloudBackend, CloudError, Expect, save_meta, sync};
use game::save::{MemoryStore, SaveStore, SharedStore};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;
use support::hiker::save_at;

const MAX_BODY: u64 = 64 << 20;
const CHUNK_SIZE: usize = 64 << 10;
const CHUNK_COUNT: usize = (MAX_BODY as usize) / CHUNK_SIZE;
const SOCKET_TIMEOUT: Duration = Duration::from_secs(5);
const TOKEN: &str = "oversized-test-token";

#[derive(Clone)]
enum GetAction {
    Valid {
        version: String,
        body: String,
    },
    OversizedChunked {
        version: String,
        hash: String,
        saved_at_ms: u64,
        tick: u32,
    },
    OversizedContentLength {
        version: String,
        hash: String,
        saved_at_ms: u64,
        tick: u32,
    },
    TruncatedBody {
        version: String,
        hash: String,
        saved_at_ms: u64,
        tick: u32,
    },
    ErrorOversizedContentLength {
        status: u16,
    },
}

#[derive(Clone)]
enum PutAction {
    Ok,
    OversizedChunked,
    OversizedContentLength,
    TruncatedBody,
}

#[derive(Default)]
struct ServerState {
    gets: BTreeMap<String, GetAction>,
    puts: BTreeMap<String, PutAction>,
    uploaded: BTreeMap<String, Vec<u8>>,
    next_version: u64,
}

struct MockServer {
    url: String,
    addr: SocketAddr,
    state: Arc<Mutex<ServerState>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl MockServer {
    fn start(state: ServerState) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let url = format!("http://{addr}");
        let state = Arc::new(Mutex::new(state));
        let stop = Arc::new(AtomicBool::new(false));
        let shared = state.clone();
        let stop_flag = stop.clone();
        let thread = std::thread::spawn(move || {
            loop {
                let stream = match listener.accept() {
                    Ok((stream, _)) => stream,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                };
                if stop_flag.load(Ordering::Acquire) {
                    break;
                }
                let _ = stream.set_read_timeout(Some(SOCKET_TIMEOUT));
                let _ = stream.set_write_timeout(Some(SOCKET_TIMEOUT));
                serve_one(stream, &shared);
            }
        });
        MockServer {
            url,
            addr,
            state,
            stop,
            thread: Some(thread),
        }
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(200));
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

fn read_line_retry(reader: &mut BufReader<TcpStream>, line: &mut String) -> io::Result<usize> {
    loop {
        match reader.read_line(line) {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            other => return other,
        }
    }
}

fn read_exact_retry(reader: &mut BufReader<TcpStream>, buf: &mut [u8]) -> io::Result<()> {
    let mut offset = 0;
    while offset < buf.len() {
        match reader.read(&mut buf[offset..]) {
            Ok(0) => return Err(io::Error::from(io::ErrorKind::UnexpectedEof)),
            Ok(n) => offset += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn write_all_retry(stream: &mut TcpStream, mut buf: &[u8]) -> io::Result<()> {
    while !buf.is_empty() {
        match stream.write(buf) {
            Ok(0) => return Err(io::Error::from(io::ErrorKind::WriteZero)),
            Ok(n) => buf = &buf[n..],
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn write_chunk(stream: &mut TcpStream, data: &[u8]) -> io::Result<()> {
    let header = format!("{:x}\r\n", data.len());
    write_all_retry(stream, header.as_bytes())?;
    write_all_retry(stream, data)?;
    write_all_retry(stream, b"\r\n")
}

fn send_json(stream: &mut TcpStream, status: u16, body: &Value) {
    let bytes = body.to_string().into_bytes();
    let head = format!(
        "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        bytes.len()
    );
    let _ = write_all_retry(stream, head.as_bytes()).and_then(|()| write_all_retry(stream, &bytes));
}

fn slot_headers(version: &str, hash: &str, saved_at_ms: u64, tick: u32) -> String {
    format!(
        "ETag: \"{version}\"\r\nX-Content-Hash: {hash}\r\nX-Saved-At: {saved_at_ms}\r\nX-Tick: {tick}\r\nX-Tombstone: 0\r\n"
    )
}

fn serve_one(stream: TcpStream, state: &Mutex<ServerState>) {
    let Ok(cloned) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(cloned);
    let mut out = stream;

    let mut request_line = String::new();
    match read_line_retry(&mut reader, &mut request_line) {
        Ok(0) | Err(_) => return,
        Ok(_) => {}
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_owned();
    let path = parts.next().unwrap_or("").to_owned();

    let mut headers = BTreeMap::new();
    loop {
        let mut line = String::new();
        match read_line_retry(&mut reader, &mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        let trimmed = line.trim_end();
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
    let mut req_body = vec![0u8; content_len];
    if content_len > 0 && read_exact_retry(&mut reader, &mut req_body).is_err() {
        return;
    }

    if headers.get("authorization").map(String::as_str) != Some(&format!("Bearer {TOKEN}")) {
        send_json(&mut out, 401, &json!({"error": "unauthorized"}));
        return;
    }

    let segments: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    match (method.as_str(), segments.as_slice()) {
        ("GET", ["v1", "limits"]) => {
            send_json(
                &mut out,
                200,
                &json!({"max_bytes": null, "max_slots": null}),
            );
        }
        ("GET", ["v1", "games", "hiker", "saves"]) => {
            let st = state.lock().unwrap();
            let saves: Vec<Value> = st
                .gets
                .iter()
                .filter_map(|(slot, action)| match action {
                    GetAction::Valid { version, body } => {
                        let meta = save_meta("hiker", body).unwrap();
                        Some(json!({
                            "slot": slot,
                            "version": version,
                            "content_hash": meta.content_hash,
                            "saved_at_ms": meta.saved_at_ms,
                            "tick": meta.tick,
                            "size": meta.size,
                            "tombstone": false,
                        }))
                    }
                    GetAction::OversizedChunked {
                        version,
                        hash,
                        saved_at_ms,
                        tick,
                    }
                    | GetAction::OversizedContentLength {
                        version,
                        hash,
                        saved_at_ms,
                        tick,
                    } => Some(json!({
                        "slot": slot,
                        "version": version,
                        "content_hash": hash,
                        "saved_at_ms": saved_at_ms,
                        "tick": tick,
                        "size": MAX_BODY + 1,
                        "tombstone": false,
                    })),
                    GetAction::TruncatedBody {
                        version,
                        hash,
                        saved_at_ms,
                        tick,
                    } => Some(json!({
                        "slot": slot,
                        "version": version,
                        "content_hash": hash,
                        "saved_at_ms": saved_at_ms,
                        "tick": tick,
                        "size": 4096,
                        "tombstone": false,
                    })),
                    GetAction::ErrorOversizedContentLength { .. } => None,
                })
                .collect();
            send_json(&mut out, 200, &json!({"saves": saves}));
        }
        ("GET", ["v1", "games", "hiker", "saves", slot]) => {
            let action = state.lock().unwrap().gets.get(*slot).cloned();
            match action {
                None => send_json(&mut out, 404, &json!({"error": "not_found"})),
                Some(GetAction::Valid { version, body }) => {
                    let meta = save_meta("hiker", &body).unwrap();
                    let head = format!(
                        "HTTP/1.1 200 OK\r\n{}Content-Length: {}\r\nConnection: close\r\n\r\n",
                        slot_headers(&version, &meta.content_hash, meta.saved_at_ms, meta.tick),
                        body.len()
                    );
                    let _ = write_all_retry(&mut out, head.as_bytes())
                        .and_then(|()| write_all_retry(&mut out, body.as_bytes()));
                }
                Some(GetAction::OversizedChunked {
                    version,
                    hash,
                    saved_at_ms,
                    tick,
                }) => {
                    let head = format!(
                        "HTTP/1.1 200 OK\r\n{}Transfer-Encoding: chunked\r\nConnection: close\r\n\r\n",
                        slot_headers(&version, &hash, saved_at_ms, tick),
                    );
                    if write_all_retry(&mut out, head.as_bytes()).is_err() {
                        return;
                    }
                    let chunk = [b'x'; CHUNK_SIZE];
                    for _ in 0..CHUNK_COUNT {
                        if write_chunk(&mut out, &chunk).is_err() {
                            return;
                        }
                    }
                    let _ = write_chunk(&mut out, b"x")
                        .and_then(|()| write_all_retry(&mut out, b"0\r\n\r\n"));
                }
                Some(GetAction::OversizedContentLength {
                    version,
                    hash,
                    saved_at_ms,
                    tick,
                }) => {
                    // Send headers only (zero body bytes) so this fails with Unavailable
                    // unless the client fast-rejects on Content-Length > MAX_BODY.
                    let head = format!(
                        "HTTP/1.1 200 OK\r\n{}Content-Length: {}\r\nConnection: close\r\n\r\n",
                        slot_headers(&version, &hash, saved_at_ms, tick),
                        MAX_BODY + 1,
                    );
                    let _ = write_all_retry(&mut out, head.as_bytes());
                }
                Some(GetAction::TruncatedBody {
                    version,
                    hash,
                    saved_at_ms,
                    tick,
                }) => {
                    let head = format!(
                        "HTTP/1.1 200 OK\r\n{}Content-Length: 4096\r\nConnection: close\r\n\r\n",
                        slot_headers(&version, &hash, saved_at_ms, tick),
                    );
                    let _ = write_all_retry(&mut out, head.as_bytes())
                        .and_then(|()| write_all_retry(&mut out, b"partial-payload!"));
                }
                Some(GetAction::ErrorOversizedContentLength { status }) => {
                    let head = format!(
                        "HTTP/1.1 {status} ERR\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        MAX_BODY + 1,
                    );
                    let _ = write_all_retry(&mut out, head.as_bytes());
                }
            }
        }
        ("PUT", ["v1", "games", "hiker", "saves", slot]) => {
            let (action, version) = {
                let mut st = state.lock().unwrap();
                st.next_version += 1;
                let action = st.puts.get(*slot).cloned().unwrap_or(PutAction::Ok);
                if matches!(action, PutAction::Ok) {
                    st.uploaded.insert((*slot).to_owned(), req_body.clone());
                }
                (action, format!("v{}", st.next_version))
            };
            let hash = headers.get("x-content-hash").cloned().unwrap_or_default();
            let saved_at_ms: u64 = headers
                .get("x-saved-at")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
            let tick: u32 = headers
                .get("x-tick")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
            let tombstone = headers.get("x-tombstone").is_some_and(|v| v == "1");
            match action {
                PutAction::Ok => {
                    send_json(
                        &mut out,
                        200,
                        &json!({
                            "slot": slot,
                            "version": version,
                            "content_hash": hash,
                            "saved_at_ms": saved_at_ms,
                            "tick": tick,
                            "size": req_body.len(),
                            "tombstone": tombstone,
                        }),
                    );
                }
                PutAction::OversizedChunked => {
                    let head = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n";
                    if write_all_retry(&mut out, head.as_bytes()).is_err() {
                        return;
                    }
                    let prefix = format!(
                        "{{\"slot\":\"{slot}\",\"version\":\"{version}\",\"content_hash\":\"{hash}\",\"saved_at_ms\":{saved_at_ms},\"tick\":{tick},\"size\":{},\"tombstone\":{tombstone},\"pad\":\"",
                        req_body.len()
                    );
                    if write_chunk(&mut out, prefix.as_bytes()).is_err() {
                        return;
                    }
                    let chunk = [b'a'; CHUNK_SIZE];
                    for _ in 0..CHUNK_COUNT {
                        if write_chunk(&mut out, &chunk).is_err() {
                            return;
                        }
                    }
                    let _ = write_chunk(&mut out, b"\"}")
                        .and_then(|()| write_all_retry(&mut out, b"0\r\n\r\n"));
                }
                PutAction::OversizedContentLength => {
                    // Send headers only (zero body bytes) so this fails with Unavailable
                    // unless the client fast-rejects on Content-Length > MAX_BODY.
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        MAX_BODY + 1,
                    );
                    let _ = write_all_retry(&mut out, head.as_bytes());
                }
                PutAction::TruncatedBody => {
                    let head = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 1024\r\nConnection: close\r\n\r\n";
                    let _ = write_all_retry(&mut out, head.as_bytes())
                        .and_then(|()| write_all_retry(&mut out, b"{\"slot\":"));
                }
            }
        }
        _ => send_json(&mut out, 404, &json!({"error": "not_found"})),
    }
}

fn creds() -> Credentials {
    Credentials {
        player: "p1".into(),
        device: "d1".into(),
        token: TOKEN.into(),
    }
}

fn connect(server: &MockServer) -> HttpBackend {
    HttpBackend::connect(&server.url, creds()).unwrap()
}

#[test]
fn oversized_download_returns_too_large_not_unavailable() {
    let mut state = ServerState::default();
    state.gets.insert(
        "huge".into(),
        GetAction::OversizedChunked {
            version: "v1".into(),
            hash: "0123456789abcdef".into(),
            saved_at_ms: 1000,
            tick: 10,
        },
    );
    state.gets.insert(
        "huge_cl".into(),
        GetAction::OversizedContentLength {
            version: "v2".into(),
            hash: "fedcba9876543210".into(),
            saved_at_ms: 2000,
            tick: 20,
        },
    );
    let server = MockServer::start(state);
    let mut backend = connect(&server);

    assert_eq!(
        backend.download("hiker", "huge"),
        Err(CloudError::TooLarge { max: MAX_BODY })
    );
    assert_eq!(
        backend.download("hiker", "huge_cl"),
        Err(CloudError::TooLarge { max: MAX_BODY })
    );
}

#[test]
fn sync_continues_past_oversized_download_in_both_orders() {
    let ok_save = save_at(12, 5000);
    let expected_err = CloudError::TooLarge { max: MAX_BODY }.to_string();

    for (oversized_slot, healthy_slot) in [("alpha", "beta"), ("omega", "alpha")] {
        let mut state = ServerState::default();
        state.gets.insert(
            oversized_slot.into(),
            GetAction::OversizedChunked {
                version: "v1".into(),
                hash: "1111222233334444".into(),
                saved_at_ms: 4000,
                tick: 8,
            },
        );
        state.gets.insert(
            healthy_slot.into(),
            GetAction::Valid {
                version: "v2".into(),
                body: ok_save.clone(),
            },
        );
        let server = MockServer::start(state);
        let store = SharedStore::new(MemoryStore::default());
        let mut backend = connect(&server);

        let report = sync("hiker", &store, &mut backend, 6000);
        assert_eq!(
            report.stopped, None,
            "sync aborted on oversized slot {oversized_slot}: {report:?}"
        );
        assert_eq!(
            report.failed,
            vec![(oversized_slot.to_owned(), expected_err.clone())]
        );
        assert_eq!(report.downloaded, vec![healthy_slot.to_owned()]);
        assert_eq!(
            store.read(healthy_slot).unwrap().as_deref(),
            Some(ok_save.as_str())
        );
        assert_eq!(store.read(oversized_slot).unwrap(), None);
    }
}

#[test]
fn oversized_upload_reply_fails_only_that_slot() {
    let save_a = save_at(10, 1000);
    let save_b = save_at(20, 2000);
    let meta_a = save_meta("hiker", &save_a).unwrap();

    let mut state = ServerState::default();
    state
        .puts
        .insert("alpha".into(), PutAction::OversizedChunked);
    state
        .puts
        .insert("alpha_cl".into(), PutAction::OversizedContentLength);
    state.puts.insert("beta".into(), PutAction::Ok);
    let server = MockServer::start(state);
    let mut backend = connect(&server);

    assert_eq!(
        backend.upload(
            "hiker",
            "alpha",
            save_a.as_bytes(),
            &meta_a,
            &Expect::Absent
        ),
        Err(CloudError::TooLarge { max: MAX_BODY })
    );
    assert_eq!(
        backend.upload(
            "hiker",
            "alpha_cl",
            save_a.as_bytes(),
            &meta_a,
            &Expect::Absent
        ),
        Err(CloudError::TooLarge { max: MAX_BODY })
    );

    let store = SharedStore::new(MemoryStore::default());
    store.clone().write("alpha", &save_a).unwrap();
    store.clone().write("beta", &save_b).unwrap();

    let report = sync("hiker", &store, &mut backend, 3000);
    assert_eq!(
        report.stopped, None,
        "sync aborted on oversized PUT reply: {report:?}"
    );
    assert_eq!(
        report.failed,
        vec![(
            "alpha".to_owned(),
            CloudError::TooLarge { max: MAX_BODY }.to_string()
        )]
    );
    assert_eq!(report.uploaded, vec!["beta".to_owned()]);
    assert_eq!(
        server
            .state
            .lock()
            .unwrap()
            .uploaded
            .get("beta")
            .map(Vec::as_slice),
        Some(save_b.as_bytes())
    );
}

#[test]
fn truncated_body_still_returns_unavailable() {
    let ok_save = save_at(15, 7000);
    let meta_ok = save_meta("hiker", &ok_save).unwrap();

    let mut state = ServerState::default();
    state.gets.insert(
        "alpha".into(),
        GetAction::TruncatedBody {
            version: "v1".into(),
            hash: "aaaa1111bbbb2222".into(),
            saved_at_ms: 6000,
            tick: 12,
        },
    );
    state.gets.insert(
        "beta".into(),
        GetAction::Valid {
            version: "v2".into(),
            body: ok_save.clone(),
        },
    );
    state.puts.insert("cut".into(), PutAction::TruncatedBody);
    let server = MockServer::start(state);
    let mut backend = connect(&server);

    let dl_err = backend.download("hiker", "alpha").unwrap_err();
    assert!(
        matches!(dl_err, CloudError::Unavailable(_)),
        "expected Unavailable on mid-body drop during download, got {dl_err:?}"
    );

    let ul_err = backend
        .upload(
            "hiker",
            "cut",
            ok_save.as_bytes(),
            &meta_ok,
            &Expect::Absent,
        )
        .unwrap_err();
    assert!(
        matches!(ul_err, CloudError::Unavailable(_)),
        "expected Unavailable on mid-body drop during upload, got {ul_err:?}"
    );

    let store = SharedStore::new(MemoryStore::default());
    let report = sync("hiker", &store, &mut backend, 8000);
    assert!(
        matches!(report.stopped, Some(CloudError::Unavailable(_))),
        "expected sync to stop with Unavailable on mid-body drop, got {report:?}"
    );
    assert!(report.downloaded.is_empty());
}

#[test]
fn error_responses_with_oversized_content_length_preserve_status_mapping() {
    let mut state = ServerState::default();
    state.gets.insert(
        "err503".into(),
        GetAction::ErrorOversizedContentLength { status: 503 },
    );
    state.gets.insert(
        "err401".into(),
        GetAction::ErrorOversizedContentLength { status: 401 },
    );
    let server = MockServer::start(state);
    let mut backend = connect(&server);

    let err_503 = backend.download("hiker", "err503").unwrap_err();
    assert!(
        matches!(err_503, CloudError::Unavailable(_)),
        "expected Unavailable for 503 with oversized Content-Length, got {err_503:?}"
    );
    assert_eq!(
        backend.download("hiker", "err401"),
        Err(CloudError::Unauthorized)
    );
}
