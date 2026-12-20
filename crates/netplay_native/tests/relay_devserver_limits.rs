//! OP-15: a client cannot hold the development server's handshake open by trickling bytes, and one address cannot
//! take every connection.

use netplay_native::devserver::DevServer;
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::thread;
use std::time::{Duration, Instant};

/// Whether the server has closed `stream`: a read returns end of file or an error other than a timeout.
fn closed_by_server(stream: &mut TcpStream) -> bool {
    let mut buf = [0u8; 512];
    match stream.read(&mut buf) {
        Ok(0) => true,
        Ok(_) => false,
        Err(e) => !matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut),
    }
}

fn raw(addr: SocketAddr) -> TcpStream {
    let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).expect("tcp connect");
    stream
        .set_read_timeout(Some(Duration::from_millis(50)))
        .unwrap();
    stream
}

#[test]
fn a_trickled_handshake_is_cut_at_the_deadline() {
    let addr = DevServer::bind("127.0.0.1:0")
        .unwrap()
        .handshake_deadline(Duration::from_millis(400))
        .spawn()
        .unwrap();
    let mut stream = raw(addr);
    let started = Instant::now();
    stream.write_all(b"GET /v1/rooms/new HTTP/1.1\r\n").unwrap();
    let mut cut = None;
    while started.elapsed() < Duration::from_secs(3) {
        // One header line every 100 ms: each read on the server finishes well inside any per-read timeout.
        if stream.write_all(b"X-Slow: 1\r\n").is_err() || closed_by_server(&mut stream) {
            cut = Some(started.elapsed());
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    let cut = cut.expect("the server kept a trickled handshake open for 3 s");
    assert!(cut < Duration::from_millis(1500), "cut after {cut:?}");
}

#[test]
fn one_address_gets_its_most_connections_only() {
    let addr = DevServer::bind("127.0.0.1:0")
        .unwrap()
        .handshake_deadline(Duration::from_secs(10))
        .connections_per_address(3)
        .spawn()
        .unwrap();
    let mut held: Vec<TcpStream> = (0..3).map(|_| raw(addr)).collect();
    thread::sleep(Duration::from_millis(100));
    let mut extra = raw(addr);
    let refused_by = Instant::now() + Duration::from_secs(2);
    while !closed_by_server(&mut extra) {
        assert!(
            Instant::now() < refused_by,
            "a fourth connection from one address stayed open"
        );
    }
    for stream in &mut held {
        assert!(
            !closed_by_server(stream),
            "a connection within the limit was closed"
        );
    }
    drop(held.pop());
    let admitted_by = Instant::now() + Duration::from_secs(2);
    loop {
        thread::sleep(Duration::from_millis(50));
        let mut again = raw(addr);
        thread::sleep(Duration::from_millis(50));
        if !closed_by_server(&mut again) {
            break;
        }
        assert!(
            Instant::now() < admitted_by,
            "a freed connection slot was not reused"
        );
    }
}
