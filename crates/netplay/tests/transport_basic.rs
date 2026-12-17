//! RN-9c: Transport trait, Group relay ids, LinkEvent, and Loopback basics (rules 28, 31).

use netplay::PeerId;
use netplay::sim::{LinkModel, SimNet};
use netplay::transport::{Group, LinkEvent, Loopback, Transport};
use netplay::wire::MAX_DATAGRAM;
use std::cell::RefCell;
use std::rc::Rc;

#[test]
fn loopback_transport_sends_receives_and_tracks_links() {
    assert_eq!(Group::Members.relay_id(), 0xFFFF);
    assert_eq!(Group::Players.relay_id(), 0xFFFE);
    assert_eq!(Group::Spectators.relay_id(), 0xFFFD);

    let sim = Rc::new(RefCell::new(SimNet::new(1)));
    let mut a = Loopback::open(Rc::clone(&sim), PeerId(1));
    let mut b = Loopback::open(Rc::clone(&sim), PeerId(2));
    assert_eq!(a.kind(), "loopback");
    assert!(!a.send_group(Group::Players, b"x"));

    a.send(PeerId(2), b"hello");
    a.send(PeerId(2), &vec![0u8; MAX_DATAGRAM + 1]);
    assert_eq!(a.oversize_refused(), 1);

    let mut out = Vec::new();
    b.poll(10, &mut out);
    assert_eq!(b.take_link_events(), vec![LinkEvent::Up(PeerId(1))]);
    assert_eq!(out, vec![(PeerId(1), b"hello".to_vec())]);

    a.close();
    b.poll(20, &mut out);
    assert_eq!(b.take_link_events(), vec![LinkEvent::Down(PeerId(1))]);
}

#[test]
fn loopback_delayed_packet_from_closed_peer_does_not_flap_link_events() {
    let mut net = SimNet::new(7);
    net.set_default_model(LinkModel {
        latency_ms: 25,
        ..LinkModel::default()
    });
    let sim = Rc::new(RefCell::new(net));
    let mut a = Loopback::open(Rc::clone(&sim), PeerId(1));
    let mut b = Loopback::open(Rc::clone(&sim), PeerId(2));

    let mut out = Vec::new();
    b.poll(0, &mut out);
    assert_eq!(b.take_link_events(), vec![LinkEvent::Up(PeerId(1))]);

    a.send(PeerId(2), b"leave-1");
    sim.borrow_mut().advance_ms(5);
    a.send(PeerId(2), b"leave-2");
    a.close();

    // Intermediate poll (60 Hz cadence) observes Down before delayed packets arrive.
    out.clear();
    b.poll(16, &mut out);
    assert!(out.is_empty());
    assert_eq!(b.take_link_events(), vec![LinkEvent::Down(PeerId(1))]);

    // First delayed packet arrives at t=25 ms: delivered with NO spurious Up/Down flap.
    out.clear();
    b.poll(25, &mut out);
    assert_eq!(out, vec![(PeerId(1), b"leave-1".to_vec())]);
    assert!(b.take_link_events().is_empty());

    // Second delayed packet arrives at t=30 ms: still NO spurious Up/Down flap.
    out.clear();
    b.poll(30, &mut out);
    assert_eq!(out, vec![(PeerId(1), b"leave-2".to_vec())]);
    assert!(b.take_link_events().is_empty());

    // Peer 1 re-opening later transitions cleanly back to Up.
    let mut a_reopen = Loopback::open(Rc::clone(&sim), PeerId(1));
    b.poll(35, &mut out);
    assert_eq!(b.take_link_events(), vec![LinkEvent::Up(PeerId(1))]);
    a_reopen.close();
    b.poll(40, &mut out);
    assert_eq!(b.take_link_events(), vec![LinkEvent::Down(PeerId(1))]);

    // Also cover a peer that sends two packets and closes before receiver ever polled Up.
    let mut c = Loopback::open(Rc::clone(&sim), PeerId(3));
    c.send(PeerId(2), b"one-shot-1");
    sim.borrow_mut().advance_ms(5);
    c.send(PeerId(2), b"one-shot-2");
    c.close();
    out.clear();
    b.poll(65, &mut out);
    assert_eq!(out, vec![(PeerId(3), b"one-shot-1".to_vec())]);
    assert_eq!(
        b.take_link_events(),
        vec![LinkEvent::Up(PeerId(3)), LinkEvent::Down(PeerId(3))]
    );
    out.clear();
    b.poll(75, &mut out);
    assert_eq!(out, vec![(PeerId(3), b"one-shot-2".to_vec())]);
    assert!(b.take_link_events().is_empty());
}
