//! OP-18: relay URLs with IPv6 literals get the scheme's default port, and every resolved address is tried in turn.

use netplay_native::ws::{connect_any, host_port};
use std::net::{SocketAddr, TcpListener};
use std::time::Duration;

#[test]
fn ipv6_literals_get_the_default_port() {
    assert_eq!(host_port("[::1]", false), "[::1]:80");
    assert_eq!(host_port("[::1]", true), "[::1]:443");
    assert_eq!(host_port("[2001:db8::7]:9300", true), "[2001:db8::7]:9300");
    assert_eq!(
        host_port("relay.example.com", true),
        "relay.example.com:443"
    );
    assert_eq!(host_port("127.0.0.1:9300", false), "127.0.0.1:9300");
}

/// An address nothing listens on: a port bound then released.
fn closed_addr() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    addr
}

#[test]
fn the_next_address_is_tried_when_one_refuses() {
    let open = TcpListener::bind("127.0.0.1:0").unwrap();
    let addrs = [closed_addr(), open.local_addr().unwrap()];
    let stream = connect_any(&addrs, Duration::from_secs(2)).expect("the second address answers");
    assert_eq!(stream.peer_addr().unwrap(), addrs[1]);
    assert!(connect_any(&[closed_addr()], Duration::from_secs(2)).is_err());
    assert!(connect_any(&[], Duration::from_secs(2)).is_err());
}
