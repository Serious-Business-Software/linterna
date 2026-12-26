//! End-to-end integration and conformance tests for `store_http::HttpStore` against a real local
//! HTTP/1.1 test server speaking `docs/store-protocol.md`.

use game::purchases::{Outcome, Product};
use game::save::MemoryStore;
use serde_json::{Value, json};
use services::Service;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use store::{StoreAnswer, StoreBackend, StoreRequest, StoreService, TransactionId, conformance};
use store_http::{HttpStore, HttpStoreConfig};

static PRODUCTS: [Product; 2] = [
    Product::unlock("full_game", "Full Game", "Unlocks every level.").test_price("$4.99"),
    Product::unlock("retired_pack", "Old Pack", "No longer sold.")
        .test_price("$1.99")
        .retired(),
];

const SECRET_TOKEN: &str = "tok-super-secret-9f8e7d6c";

#[derive(Clone)]
struct PendingTx {
    product: String,
    transaction: String,
    quantity: u32,
}

struct ServerState {
    expected_token: Option<String>,
    owned: BTreeSet<String>,
    pending: Vec<PendingTx>,
    finished: BTreeSet<String>,
    next_tx: u32,
    fail_status: Option<u16>,
    echo_auth_on_error: bool,
    manage_status: u16,
    requests: Vec<(String, String, Option<String>)>,
    fixed_checkout: Option<String>,
}

impl Default for ServerState {
    fn default() -> Self {
        Self {
            expected_token: Some(SECRET_TOKEN.into()),
            owned: BTreeSet::new(),
            pending: Vec::new(),
            finished: BTreeSet::new(),
            next_tx: 0,
            fail_status: None,
            echo_auth_on_error: false,
            manage_status: 200,
            requests: Vec::new(),
            fixed_checkout: None,
        }
    }
}

struct TestStoreServer {
    url: String,
    addr: SocketAddr,
    state: Arc<Mutex<ServerState>>,
    outcome_tx: mpsc::Sender<Outcome>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl TestStoreServer {
    fn start(state: ServerState) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let url = format!("http://{addr}");
        let state = Arc::new(Mutex::new(state));
        let (outcome_tx, outcome_rx) = mpsc::channel::<Outcome>();
        let outcome_rx = Arc::new(Mutex::new(outcome_rx));
        let stop = Arc::new(AtomicBool::new(false));

        let srv_state = Arc::clone(&state);
        let srv_stop = Arc::clone(&stop);
        let handle = thread::spawn(move || {
            for incoming in listener.incoming() {
                if srv_stop.load(Ordering::Acquire) {
                    break;
                }
                let Ok(stream) = incoming else { continue };
                let st = Arc::clone(&srv_state);
                let rx = Arc::clone(&outcome_rx);
                thread::spawn(move || serve_connection(stream, &st, &rx));
            }
        });

        Self {
            url,
            addr,
            state,
            outcome_tx,
            stop,
            handle: Some(handle),
        }
    }

    fn choose(&self, outcome: Outcome) {
        self.outcome_tx.send(outcome).unwrap();
    }
}

impl Drop for TestStoreServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = TcpStream::connect(self.addr);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

struct HttpRequest {
    method: String,
    target: String,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
}

fn serve_connection(
    stream: TcpStream,
    state: &Mutex<ServerState>,
    outcome_rx: &Mutex<mpsc::Receiver<Outcome>>,
) {
    let Ok(cloned) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(cloned);
    let mut writer = stream;
    loop {
        let mut request_line = String::new();
        match reader.read_line(&mut request_line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        let mut parts = request_line.split_whitespace();
        let method = parts.next().unwrap_or_default().to_owned();
        let target = parts.next().unwrap_or_default().to_owned();
        let mut headers = BTreeMap::new();
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                return;
            }
            let trimmed = line.trim_end();
            if trimmed.is_empty() {
                break;
            }
            if let Some((k, v)) = trimmed.split_once(':') {
                headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
            }
        }
        let len = headers
            .get("content-length")
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(0);
        let mut body = vec![0u8; len];
        if len > 0 && reader.read_exact(&mut body).is_err() {
            return;
        }

        let req = HttpRequest {
            method,
            target,
            headers,
            body,
        };
        let (status, resp_body) = handle_request(&req, state, outcome_rx);
        let head = format!(
            "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
            resp_body.len()
        );
        if writer
            .write_all(head.as_bytes())
            .and_then(|()| writer.write_all(&resp_body))
            .is_err()
        {
            return;
        }
    }
}

fn json_reply(status: u16, value: Value) -> (u16, Vec<u8>) {
    (status, value.to_string().into_bytes())
}

fn owned_payload(st: &ServerState) -> Value {
    let owned: Vec<&String> = st.owned.iter().collect();
    let pending: Vec<Value> = st
        .pending
        .iter()
        .map(|p| {
            json!({
                "product": p.product,
                "transaction": p.transaction,
                "quantity": p.quantity,
            })
        })
        .collect();
    json!({ "owned": owned, "pending": pending })
}

fn handle_request(
    req: &HttpRequest,
    state: &Mutex<ServerState>,
    outcome_rx: &Mutex<mpsc::Receiver<Outcome>>,
) -> (u16, Vec<u8>) {
    let auth = req.headers.get("authorization").cloned();
    {
        let mut st = state.lock().unwrap();
        st.requests
            .push((req.method.clone(), req.target.clone(), auth.clone()));
        if let Some(status) = st.fail_status {
            let detail = if st.echo_auth_on_error {
                auth.unwrap_or_default()
            } else {
                "server_error".into()
            };
            return json_reply(status, json!({ "error": detail }));
        }
        if let Some(expected) = &st.expected_token {
            let expected_header = format!("Bearer {expected}");
            if auth.as_deref() != Some(expected_header.as_str()) {
                let detail = if st.echo_auth_on_error {
                    auth.unwrap_or_default()
                } else {
                    "unauthorized".into()
                };
                return json_reply(401, json!({ "error": detail }));
            }
        }
    }

    let (path, query) = req.target.split_once('?').unwrap_or((&req.target, ""));
    match (req.method.as_str(), path) {
        ("GET", "/v1/store/products") => {
            if query != "game=garden" {
                return json_reply(400, json!({ "error": "unknown_game" }));
            }
            json_reply(
                200,
                json!({
                    "products": [
                        { "product": "full_game", "title": "Full Game", "price": "$4.99" }
                    ]
                }),
            )
        }
        ("GET", "/v1/store/owned") => {
            if query != "game=garden" {
                return json_reply(400, json!({ "error": "unknown_game" }));
            }
            let st = state.lock().unwrap();
            json_reply(200, owned_payload(&st))
        }
        ("POST", "/v1/store/checkout") => {
            let body: Value = serde_json::from_slice(&req.body).unwrap_or_default();
            let product = body["product"].as_str().unwrap_or_default().to_owned();
            if body["game"].as_str() != Some("garden") || product.is_empty() {
                return json_reply(400, json!({ "error": "bad_checkout" }));
            }
            let fixed = state.lock().unwrap().fixed_checkout.clone();
            if let Some(outcome) = fixed {
                return json_reply(200, json!({ "outcome": outcome }));
            }
            let outcome = outcome_rx
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(5))
                .unwrap_or(Outcome::Failed);
            match outcome {
                Outcome::Purchased => {
                    let mut st = state.lock().unwrap();
                    st.next_tx += 1;
                    let tx = format!("http-tx-{}", st.next_tx);
                    st.owned.insert(product.clone());
                    st.pending.push(PendingTx {
                        product,
                        transaction: tx.clone(),
                        quantity: 1,
                    });
                    json_reply(
                        200,
                        json!({ "outcome": "purchased", "transaction": tx, "quantity": 1 }),
                    )
                }
                Outcome::Cancelled => json_reply(200, json!({ "outcome": "cancelled" })),
                Outcome::Pending => json_reply(200, json!({ "outcome": "pending" })),
                _ => json_reply(200, json!({ "outcome": "failed" })),
            }
        }
        ("POST", "/v1/store/finish") => {
            let body: Value = serde_json::from_slice(&req.body).unwrap_or_default();
            let tx = body["transaction"].as_str().unwrap_or_default();
            if body["game"].as_str() != Some("garden") || tx.is_empty() {
                return json_reply(400, json!({ "error": "bad_finish" }));
            }
            let mut st = state.lock().unwrap();
            st.pending.retain(|p| p.transaction != tx);
            st.finished.insert(tx.to_owned());
            json_reply(200, json!({ "finished": true }))
        }
        ("POST", "/v1/store/restore") => {
            let body: Value = serde_json::from_slice(&req.body).unwrap_or_default();
            if body["game"].as_str() != Some("garden") {
                return json_reply(400, json!({ "error": "bad_restore" }));
            }
            let st = state.lock().unwrap();
            json_reply(200, owned_payload(&st))
        }
        ("POST", "/v1/store/manage") => {
            let st = state.lock().unwrap();
            json_reply(st.manage_status, json!({}))
        }
        _ => json_reply(404, json!({ "error": "not_found" })),
    }
}

fn open_store(url: &str, token: Option<&str>) -> HttpStore {
    HttpStore::new(HttpStoreConfig {
        base_url: url.into(),
        game: "garden".into(),
        bearer_token: token.map(str::to_owned),
        timeout: Duration::from_secs(5),
    })
    .unwrap()
}

fn poll_until(backend: &mut HttpStore, timeout: Duration) -> StoreAnswer {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if let Some(answer) = backend.poll() {
            return answer;
        }
        thread::sleep(Duration::from_millis(2));
    }
    panic!("timed out waiting for StoreAnswer after {timeout:?}");
}

#[test]
fn conformance_suite_passes_against_local_http_server() {
    let server = TestStoreServer::start(ServerState::default());
    conformance::check(
        &PRODUCTS,
        Duration::from_millis(500),
        || open_store(&server.url, Some(SECRET_TOKEN)),
        |outcome| server.choose(outcome),
    )
    .unwrap();

    let st = server.state.lock().unwrap();
    let expected_auth = format!("Bearer {SECRET_TOKEN}");
    assert!(
        !st.requests.is_empty(),
        "server should have recorded requests"
    );
    for (method, target, auth) in &st.requests {
        assert_eq!(
            auth.as_deref(),
            Some(expected_auth.as_str()),
            "missing auth header on {method} {target}"
        );
    }
    assert!(
        st.finished.contains("http-tx-1"),
        "transaction must be finished"
    );
    assert!(
        st.pending.is_empty(),
        "finished transaction must leave pending"
    );
}

#[test]
fn bearer_token_is_sent_and_never_leaks_into_id_or_errors() {
    let server = TestStoreServer::start(ServerState {
        echo_auth_on_error: true,
        ..Default::default()
    });

    let config = HttpStoreConfig {
        base_url: format!("{}/", server.url),
        game: "garden".into(),
        bearer_token: Some(SECRET_TOKEN.into()),
        timeout: Duration::from_secs(5),
    };
    assert!(
        !format!("{config:?}").contains(SECRET_TOKEN),
        "Debug for HttpStoreConfig must redact bearer_token"
    );

    let mut backend = HttpStore::new(config).unwrap();
    assert_eq!(backend.id(), format!("http:{}", server.url));
    assert!(!backend.id().contains(SECRET_TOKEN));
    assert!(!format!("{backend:?}").contains(SECRET_TOKEN));

    // Trigger 500 where the hostile server echoes the Authorization header in its response body.
    server.state.lock().unwrap().fail_status = Some(500);
    backend.begin(StoreRequest::Refresh);
    let answer = poll_until(&mut backend, Duration::from_secs(5));
    match answer {
        StoreAnswer::Unavailable(msg) => {
            assert!(msg.contains("500"), "unexpected message: {msg}");
            assert!(
                !msg.contains(SECRET_TOKEN),
                "secret token leaked into Unavailable error: {msg}"
            );
        }
        other => panic!("expected Unavailable, got {other:?}"),
    }

    // Trigger 401 with a different token and verify that token never leaks either.
    server.state.lock().unwrap().fail_status = None;
    let wrong_secret = "tok-wrong-secret-xyz";
    let mut unauth = open_store(&server.url, Some(wrong_secret));
    unauth.begin(StoreRequest::Products(&PRODUCTS));
    match poll_until(&mut unauth, Duration::from_secs(5)) {
        StoreAnswer::Unavailable(msg) => {
            assert!(msg.contains("401"), "unexpected message: {msg}");
            assert!(!msg.contains(wrong_secret));
            assert!(!msg.contains(SECRET_TOKEN));
        }
        other => panic!("expected Unavailable on 401, got {other:?}"),
    }
}

#[test]
fn server_errors_and_connection_refused_degrade_gracefully_without_blocking() {
    let server = TestStoreServer::start(ServerState {
        fail_status: Some(500),
        ..Default::default()
    });
    let mut backend = open_store(&server.url, Some(SECRET_TOKEN));

    backend.begin(StoreRequest::Products(&PRODUCTS));
    assert!(matches!(
        poll_until(&mut backend, Duration::from_secs(5)),
        StoreAnswer::Unavailable(_)
    ));

    backend.begin(StoreRequest::Refresh);
    assert!(matches!(
        poll_until(&mut backend, Duration::from_secs(5)),
        StoreAnswer::Unavailable(_)
    ));

    backend.begin(StoreRequest::Buy {
        product: "full_game".into(),
    });
    assert_eq!(
        poll_until(&mut backend, Duration::from_secs(5)),
        StoreAnswer::Ended {
            product: Some("full_game".into()),
            outcome: Outcome::Failed,
        }
    );

    backend.begin(StoreRequest::Finish(TransactionId("tx-9".into())));
    assert!(matches!(
        poll_until(&mut backend, Duration::from_secs(5)),
        StoreAnswer::Unavailable(_)
    ));

    backend.begin(StoreRequest::Restore);
    assert!(matches!(
        poll_until(&mut backend, Duration::from_secs(5)),
        StoreAnswer::Unavailable(_)
    ));

    // Manage: 404 maps to Unavailable; 200 succeeds quietly; checkout pending/failed map cleanly.
    {
        let mut st = server.state.lock().unwrap();
        st.fail_status = None;
        st.manage_status = 404;
        st.fixed_checkout = Some("pending".into());
    }
    backend.begin(StoreRequest::Manage);
    assert!(matches!(
        poll_until(&mut backend, Duration::from_secs(5)),
        StoreAnswer::Unavailable(_)
    ));
    backend.begin(StoreRequest::Buy {
        product: "full_game".into(),
    });
    assert_eq!(
        poll_until(&mut backend, Duration::from_secs(5)),
        StoreAnswer::Ended {
            product: Some("full_game".into()),
            outcome: Outcome::Pending,
        }
    );
    {
        let mut st = server.state.lock().unwrap();
        st.manage_status = 200;
        st.fixed_checkout = Some("failed".into());
    }
    backend.begin(StoreRequest::Manage);
    backend.begin(StoreRequest::Buy {
        product: "full_game".into(),
    });
    assert_eq!(
        poll_until(&mut backend, Duration::from_secs(5)),
        StoreAnswer::Ended {
            product: Some("full_game".into()),
            outcome: Outcome::Failed,
        }
    );

    // Connection refused on an unused local port: begin() must not block and answers degrade cleanly.
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let dead_url = format!("http://{}", closed.local_addr().unwrap());
    drop(closed);

    let mut dead = open_store(&dead_url, Some(SECRET_TOKEN));
    let started = Instant::now();
    dead.begin(StoreRequest::Refresh);
    dead.begin(StoreRequest::Buy {
        product: "full_game".into(),
    });
    assert!(
        started.elapsed() < Duration::from_millis(200),
        "begin() must not block the caller thread"
    );
    assert!(matches!(
        poll_until(&mut dead, Duration::from_secs(5)),
        StoreAnswer::Unavailable(_)
    ));
    assert_eq!(
        poll_until(&mut dead, Duration::from_secs(5)),
        StoreAnswer::Ended {
            product: Some("full_game".into()),
            outcome: Outcome::Failed,
        }
    );
}

#[test]
fn config_validation_rejects_invalid_inputs() {
    let bad_urls = [
        "",
        "ftp://example.com",
        "example.com",
        "http://",
        "https://",
        "https://user:pass@example.com",
        "https://example.com?x=1",
        "https://example.com#frag",
    ];
    for url in bad_urls {
        let res = HttpStore::new(HttpStoreConfig {
            base_url: url.into(),
            game: "garden".into(),
            bearer_token: None,
            timeout: Duration::from_secs(5),
        });
        assert!(res.is_err(), "expected error for url {url:?}");
    }

    for game in ["", "../etc", "a b", "garden&x=1"] {
        let res = HttpStore::new(HttpStoreConfig {
            base_url: "https://store.example.com".into(),
            game: game.into(),
            bearer_token: None,
            timeout: Duration::from_secs(5),
        });
        assert!(res.is_err(), "expected error for game {game:?}");
    }

    assert!(
        HttpStore::new(HttpStoreConfig {
            base_url: "https://store.example.com".into(),
            game: "garden".into(),
            bearer_token: None,
            timeout: Duration::ZERO,
        })
        .is_err()
    );

    for bad_token in ["", "bad\r\ntoken", "bad\ntoken"] {
        let res = HttpStore::new(HttpStoreConfig {
            base_url: "https://store.example.com".into(),
            game: "garden".into(),
            bearer_token: Some(bad_token.into()),
            timeout: Duration::from_secs(5),
        });
        assert!(res.is_err(), "expected error for token {bad_token:?}");
    }

    let ok = HttpStore::new(HttpStoreConfig {
        base_url: "https://store.example.com///".into(),
        game: "garden-1_a".into(),
        bearer_token: None,
        timeout: Duration::from_secs(5),
    })
    .unwrap();
    assert_eq!(ok.id(), "http:https://store.example.com");
}

#[test]
fn drop_does_not_block_on_stalled_request_and_store_service_integrates() {
    // Stalled server: accepts one TCP connection and holds it open until release_tx fires.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let stall_url = format!("http://{}", listener.local_addr().unwrap());
    let (accepted_tx, accepted_rx) = mpsc::channel::<()>();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let stall_thread = thread::spawn(move || {
        if let Ok((_stream, _)) = listener.accept() {
            let _ = accepted_tx.send(());
            let _ = release_rx.recv_timeout(Duration::from_secs(5));
        }
    });

    let mut stalled = HttpStore::new(HttpStoreConfig {
        base_url: stall_url,
        game: "garden".into(),
        bearer_token: None,
        timeout: Duration::from_secs(5),
    })
    .unwrap();
    stalled.begin(StoreRequest::Refresh);
    accepted_rx.recv_timeout(Duration::from_secs(2)).unwrap();

    let drop_start = Instant::now();
    drop(stalled);
    assert!(
        drop_start.elapsed() < Duration::from_millis(500),
        "Drop must not block waiting for a stalled HTTP request"
    );
    let _ = release_tx.send(());
    let _ = stall_thread.join();

    // End-to-end check wired into StoreService.
    let mut state = ServerState::default();
    state.owned.insert("full_game".into());
    let server = TestStoreServer::start(state);
    let backend = open_store(&server.url, Some(SECRET_TOKEN));
    let mut service = StoreService::new("garden", &PRODUCTS, backend, MemoryStore::default());

    let mut status = 0;
    let mut owned_bits = 0;
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline && (status != 1 || owned_bits != 1) {
        if let Some(sig) = service.poll(100) {
            if sig.kind == game::purchases::STATUS {
                status = sig.value;
            } else if sig.kind == game::purchases::OWNED {
                owned_bits = sig.value;
            }
        } else {
            thread::sleep(Duration::from_millis(2));
        }
    }
    assert_eq!(status, 1, "StoreService must become ready over HttpStore");
    assert_eq!(owned_bits, 1, "StoreService must observe owned unlock");
}
