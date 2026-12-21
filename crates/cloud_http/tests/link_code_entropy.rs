//! Link codes carry minimum entropy and well-formed syntax; weak or broken server codes are refused
//! before being shown to the player, and empty codes are rejected before hitting the network.

use cloud_http::{
    AUTH_SLOT, Credentials, HttpBackend, LinkCode, MIN_LINK_CODE_CHARS, validate_link_code,
};
use cloud_saves::CloudError;
use game::save::{MemoryStore, SaveStore};
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

struct MockLinkServer {
    url: String,
    response: Arc<Mutex<(String, u64)>>,
    requests: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl MockLinkServer {
    fn start(code: &str, expires_at_ms: u64) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock server");
        listener
            .set_nonblocking(true)
            .expect("set nonblocking accept");
        let url = format!("http://{}", listener.local_addr().expect("local addr"));
        let response = Arc::new(Mutex::new((code.to_owned(), expires_at_ms)));
        let requests = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));

        let resp_shared = Arc::clone(&response);
        let req_shared = Arc::clone(&requests);
        let stop_shared = Arc::clone(&stop);

        let handle = std::thread::spawn(move || {
            while !stop_shared.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        req_shared.fetch_add(1, Ordering::AcqRel);
                        serve_connection(stream, &resp_shared);
                    }
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(e) if e.kind() == ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });

        Self {
            url,
            response,
            requests,
            stop,
            handle: Some(handle),
        }
    }

    fn set_link_code(&self, code: &str, expires_at_ms: u64) {
        let mut guard = self.response.lock().expect("lock response");
        *guard = (code.to_owned(), expires_at_ms);
    }

    fn request_count(&self) -> usize {
        self.requests.load(Ordering::Acquire)
    }
}

impl Drop for MockLinkServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn read_line_retry(reader: &mut BufReader<TcpStream>, buf: &mut String) -> std::io::Result<usize> {
    loop {
        match reader.read_line(buf) {
            Ok(n) => return Ok(n),
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
}

fn read_exact_retry(reader: &mut BufReader<TcpStream>, buf: &mut [u8]) -> std::io::Result<()> {
    let mut offset = 0;
    while offset < buf.len() {
        match reader.read(&mut buf[offset..]) {
            Ok(0) => {
                return Err(std::io::Error::new(
                    ErrorKind::UnexpectedEof,
                    "unexpected EOF",
                ));
            }
            Ok(n) => offset += n,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn write_all_retry(stream: &mut TcpStream, mut data: &[u8]) -> std::io::Result<()> {
    while !data.is_empty() {
        match stream.write(data) {
            Ok(0) => {
                return Err(std::io::Error::new(
                    ErrorKind::WriteZero,
                    "failed to write whole buffer",
                ));
            }
            Ok(n) => data = &data[n..],
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn serve_connection(stream: TcpStream, response: &Mutex<(String, u64)>) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let Ok(read_half) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(read_half);
    let mut writer = stream;

    let mut request_line = String::new();
    let Ok(n) = read_line_retry(&mut reader, &mut request_line) else {
        return;
    };
    if n == 0 {
        return;
    }

    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let path = parts.next().unwrap_or_default();

    let mut content_length = 0usize;
    loop {
        let mut header_line = String::new();
        let Ok(read) = read_line_retry(&mut reader, &mut header_line) else {
            return;
        };
        if read == 0 {
            return;
        }
        let trimmed = header_line.trim_end();
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, val)) = trimmed.split_once(':')
            && name.trim().eq_ignore_ascii_case("content-length")
        {
            content_length = val.trim().parse().unwrap_or(0);
        }
    }

    if content_length > 0 {
        let mut body = vec![0u8; content_length];
        if read_exact_retry(&mut reader, &mut body).is_err() {
            return;
        }
    }

    let (status, reason, body) = match (method, path) {
        ("GET", "/v1/limits") => (
            200u16,
            "OK",
            r#"{"max_bytes":null,"max_slots":null}"#.to_owned(),
        ),
        ("POST", "/v1/link-codes") => {
            let (code, expires_at_ms) = response.lock().expect("lock response").clone();
            (
                200u16,
                "OK",
                serde_json::json!({ "code": code, "expires_at_ms": expires_at_ms }).to_string(),
            )
        }
        ("POST", "/v1/devices") => (401u16, "Unauthorized", r#"{"error":"bad_code"}"#.to_owned()),
        _ => (404u16, "Not Found", r#"{"error":"not_found"}"#.to_owned()),
    };

    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = write_all_retry(&mut writer, head.as_bytes())
        .and_then(|()| write_all_retry(&mut writer, body.as_bytes()));
}

fn test_creds() -> Credentials {
    Credentials {
        player: "p1".into(),
        device: "d1".into(),
        token: "secret-token".into(),
    }
}

#[test]
fn validate_link_code_accepts_sufficient_entropy_and_rejects_weak_or_malformed_codes() {
    assert_eq!(MIN_LINK_CODE_CHARS, 6);

    for valid in ["KQ7-29F", "abcdef", "A1B2-C3D4", " 9x 8y 7z ", "AAAAA1"] {
        assert!(
            validate_link_code(valid).is_ok(),
            "expected valid link code {valid:?} to be accepted"
        );
    }

    for (invalid, expected) in [
        ("", "too short"),
        ("   ", "too short"),
        ("------", "too short"),
        ("12345", "too short"),
        ("A-B-C", "too short"),
        ("000000", "identical"),
        ("aaa-AAA", "identical"),
        ("KQ7-29!", "invalid characters"),
        ("KQ7\n29F", "invalid characters"),
        ("KQ7\r29F", "invalid characters"),
        ("KQ7\t29F", "invalid characters"),
        ("KQ7-29é", "invalid characters"),
    ] {
        let result = validate_link_code(invalid);
        assert!(
            matches!(&result, Err(CloudError::Other(msg)) if msg.contains(expected)),
            "expected invalid link code {invalid:?} to return CloudError::Other containing {expected:?}, got {result:?}"
        );
    }
}

#[test]
fn link_code_refuses_weak_malformed_or_zero_expiry_server_responses() {
    let server = MockLinkServer::start("AB-12", 600_000);
    let backend = HttpBackend::connect(&server.url, test_creds()).expect("connect mock server");

    for (code, expires_at_ms, expected) in [
        ("AB-12", 600_000, "too short"),
        ("000-000", 600_000, "identical"),
        ("KQ7-29!", 600_000, "invalid characters"),
        ("KQ7-29F", 0, "expiry"),
    ] {
        server.set_link_code(code, expires_at_ms);
        let result = backend.link_code();
        assert!(
            matches!(&result, Err(CloudError::Other(msg)) if msg.contains(expected)),
            "expected CloudError::Other containing {expected:?} for ({code:?}, {expires_at_ms}), got {result:?}"
        );
    }

    server.set_link_code("KQ7-29F", 600_000);
    let valid = backend.link_code().expect("valid link code accepted");
    assert_eq!(
        valid,
        LinkCode {
            code: "KQ7-29F".into(),
            expires_at_ms: 600_000,
        }
    );
}

#[test]
fn join_rejects_empty_and_whitespace_codes_without_contacting_server() {
    let server = MockLinkServer::start("KQ7-29F", 600_000);
    let mut store = MemoryStore::default();

    for empty in ["", "   ", "\t\n"] {
        let result = HttpBackend::join(&server.url, empty, &mut store);
        assert!(
            matches!(&result, Err(CloudError::Other(msg)) if msg.contains("empty")),
            "expected CloudError::Other containing \"empty\" for {empty:?}, got {:?}",
            result.err()
        );
        assert!(
            store.read(AUTH_SLOT).unwrap().is_none(),
            "failed join must not write auth credentials"
        );
    }

    assert_eq!(
        server.request_count(),
        0,
        "empty link codes must fail locally without making any HTTP requests"
    );
}
