//! OP-6a: the development lobby and relay server speaks `docs/netplay-protocol.md` over `ws://` on localhost.

use netplay::lobby::frames::{ServerFrame, encode_relay, parse_server};
use netplay::lobby::rooms::Intent;
use netplay_native::devserver::{DevServer, intent_for_path};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;
use tungstenite::{Message, WebSocket, stream::MaybeTlsStream};

type Ws = WebSocket<MaybeTlsStream<TcpStream>>;

fn server() -> SocketAddr {
    DevServer::bind("127.0.0.1:0").unwrap().spawn().unwrap()
}

fn connect(addr: SocketAddr, path: &str) -> Ws {
    let (ws, _) = tungstenite::connect(format!("ws://{addr}{path}")).expect("handshake");
    if let MaybeTlsStream::Plain(s) = ws.get_ref() {
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    }
    ws
}

fn hello(ws: &mut Ws, name: &str) {
    let text = format!(
        r#"{{"type":"hello","protocol":1,"game":"pong","name":"{name}","slots":1,"max_slots":2,"links":0}}"#
    );
    ws.send(Message::text(text)).unwrap();
}

fn next(ws: &mut Ws) -> Message {
    loop {
        match ws.read().expect("a frame within the timeout") {
            Message::Ping(_) | Message::Pong(_) => {}
            other => return other,
        }
    }
}

fn next_frame(ws: &mut Ws) -> ServerFrame {
    match next(ws) {
        Message::Text(t) => parse_server(t.as_str()).expect("a server frame"),
        other => panic!("expected a text frame, got {other:?}"),
    }
}

#[test]
fn paths_name_an_intent() {
    assert_eq!(intent_for_path("/v1/rooms/new"), Some(Intent::Create));
    assert_eq!(
        intent_for_path("/v1/rooms/K7MQ2X"),
        Some(Intent::Join("K7MQ2X".into()))
    );
    assert_eq!(
        intent_for_path("/v1/rooms/k7m%2Dq2x?x=1"),
        Some(Intent::Join("k7m-q2x".into()))
    );
    assert_eq!(
        intent_for_path("/v1/rooms/K7%20MQ2X"),
        Some(Intent::Join("K7 MQ2X".into()))
    );
    for bad in [
        "/",
        "/v1/rooms/",
        "/v1/rooms/a/b",
        "/v2/rooms/new",
        "/v1/rooms/%zz",
        "/v1/rooms/%2",
    ] {
        assert_eq!(intent_for_path(bad), None, "{bad}");
    }
}

#[test]
fn create_join_and_relay_over_localhost() {
    let addr = server();
    let mut host = connect(addr, "/v1/rooms/new");
    hello(&mut host, "Ada");
    let code = match next_frame(&mut host) {
        ServerFrame::Joined { me, code, .. } => {
            assert_eq!(me.0, 1);
            code
        }
        other => panic!("expected joined, got {other:?}"),
    };
    let typed = format!("{}%2D{}", &code[..3], &code[3..]).to_lowercase();
    let mut guest = connect(addr, &format!("/v1/rooms/{typed}"));
    hello(&mut guest, "Grace");
    assert!(matches!(next_frame(&mut guest), ServerFrame::Joined { me, .. } if me.0 == 2));
    assert!(
        matches!(next_frame(&mut host), ServerFrame::MemberJoined { member } if member.peer.0 == 2)
    );
    guest
        .send(Message::binary(encode_relay(1, b"ping").unwrap()))
        .unwrap();
    match next(&mut host) {
        Message::Binary(b) => assert_eq!(&b[..], &encode_relay(2, b"ping").unwrap()[..]),
        other => panic!("expected a relayed frame, got {other:?}"),
    }
    host.send(Message::text(r#"{"type":"start","match_id":"42"}"#))
        .unwrap();
    for ws in [&mut host, &mut guest] {
        assert!(matches!(
            next_frame(ws),
            ServerFrame::Starting { match_id: 42, .. }
        ));
    }
    drop(guest);
    assert!(matches!(next_frame(&mut host), ServerFrame::MemberLeft { peer } if peer.0 == 2));
}

#[test]
fn refusals_and_limits_over_localhost() {
    let addr = server();
    let mut lost = connect(addr, "/v1/rooms/ZZZZZZ");
    assert!(matches!(
        next_frame(&mut lost),
        ServerFrame::Error { reason, fatal: true } if reason == "no_such_room"
    ));
    assert!(matches!(lost.read(), Ok(Message::Close(_)) | Err(_)));
    assert!(tungstenite::connect(format!("ws://{addr}/elsewhere")).is_err());
    let mut big = connect(addr, "/v1/rooms/new");
    let huge = format!(r#"{{"type":"hello","name":"{}"}}"#, "x".repeat(20 * 1024));
    let _ = big.send(Message::text(huge));
    let closed = (0..3).any(|_| matches!(big.read(), Err(_) | Ok(Message::Close(_))));
    assert!(closed, "a message over 16 KiB closes the connection");
}
