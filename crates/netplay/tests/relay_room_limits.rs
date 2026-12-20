//! OP-14: one address cannot fill the server with rooms, and a room its creator left alone goes at once.

use netplay::lobby::frames::{ServerFrame, parse_server};
use netplay::lobby::rooms::{ConnId, Intent, MAX_ROOMS_PER_ADDRESS, Out, Rooms};

fn rooms() -> Rooms {
    let mut n = 0u64;
    Rooms::new(Box::new(move || {
        n += 1;
        n.wrapping_mul(0x9E37_79B9_7F4A_7C15)
    }))
}

fn hello(name: &str) -> String {
    format!(
        r#"{{"type":"hello","protocol":1,"game":"pong","name":"{name}","slots":1,"max_slots":2,"links":0}}"#
    )
}

fn reply(out: &[(ConnId, Out)], conn: ConnId) -> Option<ServerFrame> {
    out.iter().find_map(|(c, o)| match o {
        Out::Text(t) if *c == conn => Some(parse_server(t).expect("server frame parses")),
        _ => None,
    })
}

fn create_from(r: &mut Rooms, conn: u64, from: &str) -> Option<ServerFrame> {
    r.open_from(ConnId(conn), Intent::Create, from, 0);
    r.text(ConnId(conn), &hello("Host"), 0);
    reply(&r.drain(), ConnId(conn))
}

#[test]
fn one_address_holds_at_most_its_rooms() {
    let mut r = rooms();
    for conn in 0..MAX_ROOMS_PER_ADDRESS as u64 {
        let joined = create_from(&mut r, conn, "203.0.113.7");
        assert!(
            matches!(joined, Some(ServerFrame::Joined { .. })),
            "room {conn}: {joined:?}"
        );
    }
    let refused = create_from(&mut r, 100, "203.0.113.7");
    assert_eq!(
        refused,
        Some(ServerFrame::Error {
            reason: "busy".into(),
            fatal: true
        })
    );
    let other = create_from(&mut r, 101, "198.51.100.2");
    assert!(
        matches!(other, Some(ServerFrame::Joined { .. })),
        "another address: {other:?}"
    );
    assert_eq!(r.room_count(), MAX_ROOMS_PER_ADDRESS + 1);
}

#[test]
fn leaving_frees_a_slot_for_the_same_address() {
    let mut r = rooms();
    for conn in 0..MAX_ROOMS_PER_ADDRESS as u64 {
        create_from(&mut r, conn, "203.0.113.7");
    }
    r.closed(ConnId(0), 10);
    let again = create_from(&mut r, 50, "203.0.113.7");
    assert!(
        matches!(again, Some(ServerFrame::Joined { .. })),
        "after leaving: {again:?}"
    );
}

#[test]
fn a_room_its_creator_left_alone_goes_at_once() {
    let mut r = rooms();
    let Some(ServerFrame::Joined { code, .. }) = create_from(&mut r, 1, "203.0.113.7") else {
        panic!("the room was not made");
    };
    r.closed(ConnId(1), 5);
    assert_eq!(r.room_count(), 0);
    r.open(ConnId(2), Intent::Join(code), 6);
    assert_eq!(
        reply(&r.drain(), ConnId(2)),
        Some(ServerFrame::Error {
            reason: "no_such_room".into(),
            fatal: true
        })
    );
}

#[test]
fn a_room_someone_joined_stays_until_it_expires() {
    let mut r = rooms();
    let Some(ServerFrame::Joined { code, .. }) = create_from(&mut r, 1, "203.0.113.7") else {
        panic!("the room was not made");
    };
    r.open(ConnId(2), Intent::Join(code), 1);
    r.text(ConnId(2), &hello("Bo"), 1);
    r.closed(ConnId(2), 2);
    r.closed(ConnId(1), 3);
    assert_eq!(r.room_count(), 1);
}
