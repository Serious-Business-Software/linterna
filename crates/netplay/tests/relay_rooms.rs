//! OP-2a: the reference room server's rooms: create, join, start, leave and refusals (`docs/netplay-protocol.md`,
//! rules 29, 30, 32).

use netplay::lobby::frames::{ServerFrame, parse_server};
use netplay::lobby::rooms::{ConnId, Intent, Out, Rooms};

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
fn create_join_member_events_and_start() {
    let mut r = rooms();
    let code = create(&mut r);
    let typed = format!("{}-{}", &code[..3], &code[3..]).to_lowercase();
    r.open(ConnId(2), Intent::Join(typed), 10);
    r.text(ConnId(2), &hello("pong", "Grace", 1), 10);
    let out = r.drain();
    match frames_for(&out, ConnId(2)).first() {
        Some(ServerFrame::Joined {
            me, host, members, ..
        }) => {
            assert_eq!((me.0, host.0), (2, 1));
            assert_eq!(members.iter().map(|m| m.peer.0).collect::<Vec<_>>(), [1, 2]);
        }
        other => panic!("expected joined, got {other:?}"),
    }
    assert!(matches!(
        frames_for(&out, ConnId(1)).first(),
        Some(ServerFrame::MemberJoined { member }) if member.peer.0 == 2 && member.name == "Grace"
    ));
    r.text(ConnId(2), r#"{"type":"start","match_id":"9"}"#, 20);
    assert_eq!(
        error_reason(&r.drain(), ConnId(2)),
        Some(("not_host".into(), false))
    );
    r.text(
        ConnId(1),
        r#"{"type":"start","match_id":"18446744073709551615"}"#,
        20,
    );
    let out = r.drain();
    for conn in [ConnId(1), ConnId(2)] {
        assert!(matches!(
            frames_for(&out, conn).first(),
            Some(ServerFrame::Starting { match_id: u64::MAX, members }) if members.len() == 2
        ));
    }
    r.text(ConnId(1), r#"{"type":"start","match_id":"3"}"#, 20);
    assert_eq!(
        error_reason(&r.drain(), ConnId(1)),
        Some(("already_starting".into(), false))
    );
    r.open(ConnId(3), Intent::Join(code), 30);
    r.text(ConnId(3), &hello("pong", "Late", 1), 30);
    let out = r.drain();
    assert_eq!(
        error_reason(&out, ConnId(3)),
        Some(("already_started".into(), true))
    );
    assert!(closed(&out, ConnId(3)));
}

#[test]
fn refusals() {
    let mut r = rooms();
    r.open(ConnId(9), Intent::Join("ZZZZZZ".into()), 0);
    let out = r.drain();
    assert_eq!(
        error_reason(&out, ConnId(9)),
        Some(("no_such_room".into(), true))
    );
    assert!(closed(&out, ConnId(9)));
    let code = create(&mut r);
    let cases = [
        (hello("tag", "X", 1), "wrong_game"),
        (hello("pong", "X", 4), "room_full"),
        (hello("pong", "X", 0), "spectators_unsupported"),
        (hello("pong", "", 1), "bad_hello"),
        (
            r#"{"type":"hello","protocol":2,"game":"pong","name":"X","slots":1,"max_slots":4,"links":0}"#.into(),
            "protocol",
        ),
        (r#"{"type":"start","match_id":"1"}"#.into(), "bad_frame"),
        ("{".into(), "bad_frame"),
    ];
    for (i, (text, reason)) in cases.into_iter().enumerate() {
        let conn = ConnId(100 + i as u64);
        r.open(conn, Intent::Join(code.clone()), 1);
        r.text(conn, &text, 1);
        let out = r.drain();
        assert_eq!(
            error_reason(&out, conn),
            Some((reason.into(), true)),
            "{text}"
        );
        assert!(closed(&out, conn));
        assert!(
            frames_for(&out, ConnId(1)).is_empty(),
            "host saw a refused member: {text}"
        );
    }
    r.text(ConnId(1), &hello("pong", "Again", 1), 2);
    assert_eq!(
        error_reason(&r.drain(), ConnId(1)),
        Some(("bad_frame".into(), true))
    );
}

#[test]
fn member_left_and_a_room_whose_host_left() {
    let mut r = rooms();
    let code = create(&mut r);
    r.open(ConnId(2), Intent::Join(code.clone()), 0);
    r.text(ConnId(2), &hello("pong", "B", 1), 0);
    r.drain();
    r.closed(ConnId(2), 50);
    assert!(matches!(
        frames_for(&r.drain(), ConnId(1)).first(),
        Some(ServerFrame::MemberLeft { peer }) if peer.0 == 2
    ));
    r.open(ConnId(3), Intent::Join(code.clone()), 60);
    r.text(ConnId(3), &hello("pong", "C", 1), 60);
    assert!(matches!(
        frames_for(&r.drain(), ConnId(3)).first(),
        Some(ServerFrame::Joined { me, .. }) if me.0 == 3
    ));
    r.closed(ConnId(1), 70);
    r.drain();
    r.open(ConnId(4), Intent::Join(code), 80);
    r.text(ConnId(4), &hello("pong", "D", 1), 80);
    let out = r.drain();
    assert_eq!(
        error_reason(&out, ConnId(4)),
        Some(("host_left".into(), true))
    );
    assert!(frames_for(&out, ConnId(3)).is_empty());
}

#[test]
fn colliding_codes_are_drawn_again_then_busy() {
    let mut r = Rooms::new(Box::new(|| 42));
    create_at(&mut r, ConnId(1), 0);
    r.open(ConnId(2), Intent::Create, 0);
    r.text(ConnId(2), &hello("pong", "B", 1), 0);
    assert_eq!(
        error_reason(&r.drain(), ConnId(2)),
        Some(("busy".into(), true))
    );
    assert_eq!(r.room_count(), 1);
}

fn create_at(r: &mut Rooms, conn: ConnId, now: u64) {
    r.open(conn, Intent::Create, now);
    r.text(conn, &hello("pong", "Host", 1), now);
    r.drain();
}

#[test]
fn the_creators_max_slots_caps_the_room() {
    let mut r = rooms();
    r.open(ConnId(1), Intent::Create, 0);
    r.text(ConnId(1), &hello_max("pong", "Ada", 1, 2), 0);
    let code = match frames_for(&r.drain(), ConnId(1)).first() {
        Some(ServerFrame::Joined { code, .. }) => code.clone(),
        other => panic!("expected joined, got {other:?}"),
    };
    r.open(ConnId(2), Intent::Join(code.clone()), 0);
    r.text(ConnId(2), &hello_max("pong", "B", 1, 4), 0);
    r.drain();
    r.open(ConnId(3), Intent::Join(code), 0);
    r.text(ConnId(3), &hello_max("pong", "C", 1, 2), 0);
    assert_eq!(
        error_reason(&r.drain(), ConnId(3)),
        Some(("room_full".into(), true))
    );
}
