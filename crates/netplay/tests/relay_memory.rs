//! OP-3b: the relay transport and `MemoryRelay` (contract test 18 over the relay; rules 28, 31, 36a).

use netplay::conformance::transport::{TransportHarness, transport};
use netplay::lobby::{MemoryRelay, RoomConnection, RoomEvent, RoomTarget};
use netplay::{LinkEvent, PeerId, Transport};
use std::collections::BTreeMap;

fn joined(client: &mut RoomConnection) -> (PeerId, String) {
    for _ in 0..10 {
        for event in client.poll() {
            if let RoomEvent::Joined { me, code, .. } = event {
                return (me, code);
            }
            if let RoomEvent::Closed(reason) = event {
                panic!("closed before joining: {reason}");
            }
        }
    }
    panic!("no joined event");
}

struct MemoryHarness {
    relay: MemoryRelay,
    clients: BTreeMap<PeerId, RoomConnection>,
    code: String,
}

impl TransportHarness for MemoryHarness {
    fn open(&mut self, peers: &[PeerId]) -> Vec<(PeerId, Box<dyn Transport>)> {
        let mut code = String::new();
        let mut out: Vec<(PeerId, Box<dyn Transport>)> = Vec::new();
        for (i, &want) in peers.iter().enumerate() {
            let target = if i == 0 {
                RoomTarget::Create
            } else {
                RoomTarget::Join(code.clone())
            };
            let mut client =
                RoomConnection::connect(&mut self.relay, &target, "conformance", "member", (1, 4))
                    .unwrap();
            let (me, room) = joined(&mut client);
            assert_eq!(me, want, "the relay assigns ids in join order from 1");
            code = room;
            out.push((me, Box::new(client.transport())));
            self.clients.insert(me, client);
        }
        self.code = code;
        out
    }

    fn close(&mut self, peer: PeerId) {
        if let Some(client) = self.clients.get_mut(&peer) {
            client.close();
        }
    }

    fn advance_ms(&mut self, delta_ms: u64) {
        self.relay.set_now(self.relay.now_ms() + delta_ms);
    }

    fn now_ms(&self) -> u64 {
        self.relay.now_ms()
    }

    /// Another member of the same room addresses `to`: the server stamps the outsider's own id, never `claimed`.
    fn send_from_unauthorized(&mut self, to: PeerId, _claimed: PeerId, bytes: &[u8]) -> bool {
        let target = RoomTarget::Join(self.code.clone());
        let mut outsider =
            RoomConnection::connect(&mut self.relay, &target, "conformance", "x", (1, 4)).unwrap();
        joined(&mut outsider);
        outsider.transport().send(to, bytes);
        self.clients.insert(PeerId(u16::MAX - 3), outsider);
        true
    }
}

#[test]
fn transport_conformance_over_the_memory_relay() {
    let mut harness = MemoryHarness {
        relay: MemoryRelay::new(7),
        clients: BTreeMap::new(),
        code: String::new(),
    };
    transport(&mut harness);
}

#[test]
fn room_events_reach_both_members_and_the_transport() {
    let mut relay = MemoryRelay::new(1);
    let mut host =
        RoomConnection::connect(&mut relay, &RoomTarget::Create, "pong", "Ada", (1, 2)).unwrap();
    let (me, code) = joined(&mut host);
    assert_eq!(me, PeerId(1));
    let mut guest = RoomConnection::connect(
        &mut relay,
        &RoomTarget::Join(code.to_lowercase()),
        "pong",
        "Grace",
        (1, 4),
    )
    .unwrap();
    assert_eq!(joined(&mut guest).0, PeerId(2));
    assert!(matches!(
        host.poll().as_slice(),
        [RoomEvent::MemberJoined(m)] if m.peer == PeerId(2) && m.name == "Grace"
    ));
    let mut host_t = host.transport();
    let mut guest_t = guest.transport();
    assert_eq!(host_t.take_link_events(), vec![LinkEvent::Up(PeerId(2))]);
    assert_eq!(guest_t.take_link_events(), vec![LinkEvent::Up(PeerId(1))]);
    assert_eq!(host_t.kind(), "relay");
    host.start(0xDEAD_BEEF_0000_0001);
    for client in [&mut host, &mut guest] {
        assert!(matches!(
            client.poll().as_slice(),
            [RoomEvent::Starting { match_id: 0xDEAD_BEEF_0000_0001, members }] if members.len() == 2
        ));
    }
    assert!(host_t.send_group(netplay::Group::Players, b"hi"));
    let mut got = Vec::new();
    guest_t.poll(0, &mut got);
    assert_eq!(got, vec![(PeerId(1), b"hi".to_vec())]);
    guest.close();
    let mut got = Vec::new();
    host_t.poll(0, &mut got);
    assert_eq!(
        host_t.take_link_events(),
        vec![LinkEvent::Up(PeerId(2)), LinkEvent::Down(PeerId(2))],
        "link history restarts at starting, and the leave after it is kept"
    );
    assert!(matches!(
        host.poll().as_slice(),
        [RoomEvent::MemberLeft(PeerId(2))]
    ));
}

#[test]
fn a_wrong_code_fails_the_transport_and_ends_in_no_such_room() {
    let mut relay = MemoryRelay::new(1);
    let mut lost = RoomConnection::connect(
        &mut relay,
        &RoomTarget::Join("ABCDEF".into()),
        "pong",
        "Ada",
        (1, 4),
    )
    .unwrap();
    let mut t = lost.transport();
    let events = lost.poll();
    assert!(events.contains(&RoomEvent::Error {
        reason: "no_such_room".into(),
        fatal: true
    }));
    assert!(events.contains(&RoomEvent::Closed("no_such_room".into())));
    assert_eq!(
        t.take_link_events(),
        vec![LinkEvent::Failed("no_such_room".into())]
    );
    t.send(PeerId(1), b"nothing");
    assert_eq!(relay.room_count(), 0);
}

#[test]
fn a_member_leaving_in_the_same_batch_as_starting_still_reaches_the_match() {
    let mut relay = MemoryRelay::new(2);
    let mut host =
        RoomConnection::connect(&mut relay, &RoomTarget::Create, "pong", "Ada", (1, 2)).unwrap();
    let (_, code) = joined(&mut host);
    let mut guest =
        RoomConnection::connect(&mut relay, &RoomTarget::Join(code), "pong", "Grace", (1, 2))
            .unwrap();
    joined(&mut guest);
    host.poll();
    host.start(9);
    guest.close();
    let events = host.poll();
    assert!(matches!(
        events.as_slice(),
        [RoomEvent::Starting { .. }, RoomEvent::MemberLeft(PeerId(2))]
    ));
    assert_eq!(
        host.transport().take_link_events(),
        vec![LinkEvent::Up(PeerId(2)), LinkEvent::Down(PeerId(2))]
    );
}
