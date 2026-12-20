//! OP-6c: `wss://` relay URLs go through rustls. A plain TCP listener that answers with something other than TLS
//! must fail the TLS handshake quickly, rather than being refused as an unknown scheme.

use netplay_native::WsSocket;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

#[test]
fn a_wss_url_is_attempted_over_tls() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let mut hello = [0u8; 512];
        let read = stream.read(&mut hello).unwrap_or(0);
        let _ = stream.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n");
        read > 0 && hello[0] == 0x16
    });
    let started = Instant::now();
    let error = WsSocket::connect(&format!("wss://127.0.0.1:{port}/v1/rooms/new"))
        .err()
        .expect("a plain listener cannot complete a TLS handshake");
    assert!(error.contains("tls"), "{error}");
    assert!(!error.contains("unsupported scheme"), "{error}");
    assert!(started.elapsed() < Duration::from_secs(10));
    assert!(
        server.join().unwrap(),
        "the first bytes on the wire are a TLS handshake record (0x16), not an HTTP request"
    );
}

#[test]
fn other_schemes_are_still_refused() {
    let error = WsSocket::connect("http://127.0.0.1:1/v1/rooms/new")
        .err()
        .expect("http is not a websocket scheme");
    assert!(error.contains("unsupported scheme"), "{error}");
    assert!(error.contains("wss://"), "{error}");
}
