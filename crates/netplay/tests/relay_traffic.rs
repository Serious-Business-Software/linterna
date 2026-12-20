//! OP-2b: the reference room server's relay delivery, rate limit, hello timeout and expiry
//! (`docs/netplay-protocol.md`, rules 30, 31, 36a).

use netplay::lobby::frames::{ServerFrame, encode_relay, parse_server};
use netplay::lobby::rooms::{
    ConnId, EMPTY_ROOM_MS, HELLO_TIMEOUT_MS, Intent, Out, RELAY_FRAMES_PER_SEC, ROOM_LIFETIME_MS,
    Rooms,
};

fn rooms() -> Rooms {
    let mut n = 0u64;
    Rooms::new(Box::new(move || {
        n += 1;
        n
    }))
}

fn hello(game: &str, name: &str, slots: u8) -> String {
    hello_max(game, name, slots, 4)
}

fn hello_max(game: &str, name: &str, slots: u8, max: u8) -> String {
    format!(
        r#"{{"type":"hello","protocol":1,"game":"{game}","name":"{name}","slots":{slots},"max_slots":{max},"links":0}}"#
    )
}

fn frames_for(out: &[(ConnId, Out)], conn: ConnId) -> Vec<ServerFrame> {
    out.iter()
        .filter(|(c, _)| *c == conn)
        .filter_map(|(_, o)| match o {
            Out::Text(t) => Some(parse_server(t).expect("server frame parses")),
            _ => None,
        })
        .collect()
}

fn closed(out: &[(ConnId, Out)], conn: ConnId) -> bool {
    out.iter().any(|(c, o)| *c == conn && *o == Out::Close)
}

fn error_reason(out: &[(ConnId, Out)], conn: ConnId) -> Option<(String, bool)> {
    frames_for(out, conn).into_iter().find_map(|f| match f {
        ServerFrame::Error { reason, fatal } => Some((reason, fatal)),
        _ => None,
    })
}

/// Creates a room with a host on conn 1 and returns its code.
fn create(r: &mut Rooms) -> String {
    r.open(ConnId(1), Intent::Create, 0);
    r.text(ConnId(1), &hello("pong", "Ada", 1), 0);
    match frames_for(&r.drain(), ConnId(1)).first() {
        Some(ServerFrame::Joined {
            me,
            host,
            code,
            members,
            match_id,
        }) => {
            assert_eq!((me.0, host.0, members.len(), *match_id), (1, 1, 1, None));
            code.clone()
        }
        other => panic!("expected joined, got {other:?}"),
    }
}

#[test]
fn relay_stamps_the_sender_and_fans_out_groups() {
    let mut r = rooms();
    let code = create(&mut r);
    for (conn, name) in [(2u64, "B"), (3, "C")] {
        r.open(ConnId(conn), Intent::Join(code.clone()), 0);
        r.text(ConnId(conn), &hello("pong", name, 1), 0);
    }
    r.drain();
    r.binary(ConnId(2), &encode_relay(3, b"to-three").unwrap(), 5);
    assert_eq!(
        r.drain(),
        vec![(
            ConnId(3),
            Out::Binary(encode_relay(2, b"to-three").unwrap())
        )]
    );
    r.binary(ConnId(1), &encode_relay(0xFFFF, b"all").unwrap(), 5);
    let stamped = encode_relay(1, b"all").unwrap();
    assert_eq!(
        r.drain(),
        vec![
            (ConnId(2), Out::Binary(stamped.clone())),
            (ConnId(3), Out::Binary(stamped))
        ]
    );
    r.binary(ConnId(3), &encode_relay(0xFFFE, b"players").unwrap(), 5);
    assert_eq!(r.drain().len(), 2);
    r.binary(ConnId(3), &encode_relay(0xFFFD, b"spectators").unwrap(), 5);
    r.binary(ConnId(3), &encode_relay(3, b"self").unwrap(), 5);
    r.binary(ConnId(3), &encode_relay(77, b"nobody").unwrap(), 5);
    assert!(r.drain().is_empty());
    let mut oversize = encode_relay(2, &[0u8; 1200]).unwrap();
    oversize.push(0);
    r.binary(ConnId(3), &oversize, 6);
    let out = r.drain();
    assert_eq!(
        error_reason(&out, ConnId(3)),
        Some(("bad_frame".into(), true))
    );
    assert!(matches!(
        frames_for(&out, ConnId(1)).first(),
        Some(ServerFrame::MemberLeft { peer }) if peer.0 == 3
    ));
}

#[test]
fn binary_frames_before_hello_are_refused() {
    let mut r = rooms();
    let code = create(&mut r);
    r.open(ConnId(200), Intent::Join(code), 1);
    r.binary(ConnId(200), &[1, 0, 9], 1);
    assert_eq!(
        error_reason(&r.drain(), ConnId(200)),
        Some(("bad_frame".into(), true))
    );
}

#[test]
fn the_rate_limit_drops_frames_past_240_in_a_rolling_second() {
    let mut r = rooms();
    let code = create(&mut r);
    r.open(ConnId(2), Intent::Join(code), 0);
    r.text(ConnId(2), &hello("pong", "B", 1), 0);
    r.drain();
    let frame = encode_relay(0xFFFF, b"x").unwrap();
    for _ in 0..RELAY_FRAMES_PER_SEC + 10 {
        r.binary(ConnId(1), &frame, 100);
    }
    assert_eq!(r.drain().len(), RELAY_FRAMES_PER_SEC);
    assert_eq!(r.rate_dropped(), 10);
    r.binary(ConnId(1), &frame, 1099);
    assert!(r.drain().is_empty());
    r.binary(ConnId(1), &frame, 1100);
    assert_eq!(r.drain().len(), 1);
}

#[test]
fn text_frames_count_against_the_rate_limit() {
    let mut r = rooms();
    let code = create(&mut r);
    r.open(ConnId(2), Intent::Join(code), 0);
    r.text(ConnId(2), &hello("pong", "B", 1), 0);
    r.drain();
    for _ in 0..RELAY_FRAMES_PER_SEC + 50 {
        r.text(ConnId(2), r#"{"type":"start","match_id":"1"}"#, 10);
    }
    assert_eq!(r.drain().len(), RELAY_FRAMES_PER_SEC);
    assert_eq!(r.rate_dropped(), 50);
}

#[test]
fn hello_timeout_and_expiry() {
    let mut r = rooms();
    r.open(ConnId(5), Intent::Create, 0);
    r.tick(HELLO_TIMEOUT_MS - 1);
    assert!(r.drain().is_empty());
    r.tick(HELLO_TIMEOUT_MS);
    assert_eq!(
        error_reason(&r.drain(), ConnId(5)),
        Some(("hello_timeout".into(), true))
    );
    let code = create(&mut r);
    r.open(ConnId(2), Intent::Join(code.clone()), 0);
    r.text(ConnId(2), &hello("pong", "Bo", 1), 0);
    r.closed(ConnId(1), 1_000);
    r.closed(ConnId(2), 1_000);
    r.tick(1_000 + EMPTY_ROOM_MS - 1);
    assert_eq!(r.room_count(), 1);
    r.tick(1_000 + EMPTY_ROOM_MS);
    assert_eq!(r.room_count(), 0);
    r.open(ConnId(3), Intent::Join(code), 1_000 + EMPTY_ROOM_MS);
    assert_eq!(
        error_reason(&r.drain(), ConnId(3)),
        Some(("no_such_room".into(), true))
    );
    create_at(&mut r, ConnId(7), 0);
    r.tick(ROOM_LIFETIME_MS);
    let out = r.drain();
    assert_eq!(
        error_reason(&out, ConnId(7)),
        Some(("expired".into(), true))
    );
    assert!(closed(&out, ConnId(7)));
    assert_eq!(r.room_count(), 0);
}

fn create_at(r: &mut Rooms, conn: ConnId, now: u64) {
    r.open(conn, Intent::Create, now);
    r.text(conn, &hello("pong", "Host", 1), now);
    r.drain();
}
