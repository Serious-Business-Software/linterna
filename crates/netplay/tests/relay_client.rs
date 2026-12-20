//! OP-3a: the room client checks every server frame before trusting it, and stops at the first bad one (rules 33, 36).

use netplay::PeerId;
use netplay::lobby::{
    LobbyProvider, LobbySocket, RoomConnection, RoomEvent, RoomTarget, SocketEvent,
};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

#[derive(Default)]
struct Wire {
    incoming: VecDeque<SocketEvent>,
    sent: Vec<String>,
    closed: bool,
}

struct FakeSocket(Rc<RefCell<Wire>>);

impl LobbySocket for FakeSocket {
    fn send_text(&mut self, text: &str) {
        self.0.borrow_mut().sent.push(text.into());
    }
    fn send_binary(&mut self, _bytes: &[u8]) {}
    fn poll(&mut self, out: &mut Vec<SocketEvent>) {
        out.extend(self.0.borrow_mut().incoming.drain(..));
    }
    fn close(&mut self) {
        self.0.borrow_mut().closed = true;
    }
}

struct FakeProvider(Rc<RefCell<Wire>>);

impl LobbyProvider for FakeProvider {
    fn connect(&mut self, _target: &RoomTarget) -> Result<Box<dyn LobbySocket>, String> {
        Ok(Box::new(FakeSocket(Rc::clone(&self.0))))
    }
}

fn member(peer: u16, name: &str) -> String {
    format!(r#"{{"peer":{peer},"name":"{name}","slots":1,"links":0}}"#)
}

fn joined(me: u16, host: u16, members: &[String]) -> String {
    format!(
        r#"{{"type":"joined","me":{me},"host":{host},"code":"ABCDEF","members":[{}],"match_id":null}}"#,
        members.join(",")
    )
}

fn starting(members: &[String]) -> String {
    format!(
        r#"{{"type":"starting","match_id":"5","members":[{}]}}"#,
        members.join(",")
    )
}

/// A client whose socket has opened and that has joined as peer 2 of a room hosted by peer 1.
fn client() -> (RoomConnection, Rc<RefCell<Wire>>) {
    let wire = Rc::new(RefCell::new(Wire::default()));
    let mut provider = FakeProvider(Rc::clone(&wire));
    let mut c =
        RoomConnection::connect(&mut provider, &RoomTarget::Create, "pong", "Ada", (1, 2)).unwrap();
    push(
        &wire,
        &[joined(2, 1, &[member(1, "Host"), member(2, "Ada")])],
    );
    wire.borrow_mut().incoming.push_front(SocketEvent::Open);
    let events = c.poll();
    assert!(matches!(
        events.as_slice(),
        [RoomEvent::Joined {
            me: PeerId(2),
            host: PeerId(1),
            ..
        }]
    ));
    assert!(wire.borrow().sent[0].contains(r#""type":"hello""#));
    (c, wire)
}

fn push(wire: &Rc<RefCell<Wire>>, texts: &[String]) {
    let mut w = wire.borrow_mut();
    w.incoming
        .extend(texts.iter().map(|t| SocketEvent::Text(t.clone())));
}

fn closed_by_bad_frame(events: &[RoomEvent]) -> bool {
    matches!(events.last(), Some(RoomEvent::Closed(r)) if r.starts_with("bad server frame"))
}

#[test]
fn a_consistent_room_is_reported_in_order() {
    let (mut c, wire) = client();
    push(
        &wire,
        &[
            format!(r#"{{"type":"member_joined","member":{}}}"#, member(3, "Cy")),
            r#"{"type":"member_left","peer":3}"#.into(),
            starting(&[member(1, "Host"), member(2, "Ada")]),
        ],
    );
    let events = c.poll();
    assert!(matches!(
        events.as_slice(),
        [
            RoomEvent::MemberJoined(m),
            RoomEvent::MemberLeft(PeerId(3)),
            RoomEvent::Starting { match_id: 5, members },
        ] if m.peer == PeerId(3) && members.len() == 2
    ));
    assert!(!wire.borrow().closed);
}

#[test]
fn inconsistent_server_frames_close_the_connection() {
    let host = member(1, "Host");
    let me = member(2, "Ada");
    let cases = [
        joined(2, 1, &[host.clone(), me.clone()]),
        r#"{"type":"member_left","peer":9}"#.into(),
        r#"{"type":"member_left","peer":2}"#.into(),
        format!(
            r#"{{"type":"member_joined","member":{}}}"#,
            member(1, "Again")
        ),
        format!(
            r#"{{"type":"member_joined","member":{}}}"#,
            member(0xFFFE, "Group")
        ),
        format!(r#"{{"type":"member_joined","member":{}}}"#, member(3, "")),
        starting(std::slice::from_ref(&me)),
        starting(&[host.clone(), me.clone(), member(3, "Stranger")]),
        "not json".into(),
    ];
    for case in cases {
        let (mut c, wire) = client();
        push(&wire, std::slice::from_ref(&case));
        let events = c.poll();
        assert!(closed_by_bad_frame(&events), "{case}: {events:?}");
        assert!(wire.borrow().closed, "{case}");
    }
    let (mut c, wire) = client();
    let full: Vec<String> = (3..=5)
        .map(|p| format!(r#"{{"type":"member_joined","member":{}}}"#, member(p, "M")))
        .collect();
    push(&wire, &full);
    assert!(closed_by_bad_frame(&c.poll()), "a fifth member");
}

#[test]
fn nothing_after_a_bad_frame_or_a_second_start_is_believed() {
    let roster = [member(1, "Host"), member(2, "Ada")];
    let (mut c, wire) = client();
    push(&wire, &["garbage".into(), starting(&roster)]);
    let events = c.poll();
    assert!(closed_by_bad_frame(&events));
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, RoomEvent::Starting { .. }))
    );
    assert!(c.poll().is_empty());
    let (mut c, wire) = client();
    push(&wire, &[starting(&roster), starting(&roster)]);
    let events = c.poll();
    assert!(matches!(events.first(), Some(RoomEvent::Starting { .. })));
    assert!(closed_by_bad_frame(&events));
    let (mut c, wire) = client();
    push(&wire, &[starting(&roster)]);
    c.poll();
    push(
        &wire,
        &[format!(
            r#"{{"type":"member_joined","member":{}}}"#,
            member(3, "Late")
        )],
    );
    assert!(closed_by_bad_frame(&c.poll()), "no joins after the start");
}
