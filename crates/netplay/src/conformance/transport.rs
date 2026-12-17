//! Conformance suite any [`Transport`] adapter must pass (rules 28, 36a, 50; test 18).

use crate::PeerId;
use crate::transport::{LinkEvent, Transport};
use crate::wire::MAX_DATAGRAM;
use std::collections::BTreeMap;

/// Adapter harness driven by [`transport`] to test any [`Transport`] implementation.
pub trait TransportHarness {
    /// Opens one transport endpoint per peer in `peers`.
    fn open(&mut self, peers: &[PeerId]) -> Vec<(PeerId, Box<dyn Transport>)>;
    /// Closes `peer`'s endpoint so remaining peers observe [`LinkEvent::Down`].
    fn close(&mut self, peer: PeerId);
    /// Advances time (virtual or real) by `delta_ms` milliseconds so in-flight datagrams arrive.
    fn advance_ms(&mut self, delta_ms: u64);
    /// Current clock time in integer milliseconds passed to [`Transport::poll`].
    fn now_ms(&self) -> u64;
    /// Attempts to deliver `bytes` to `to` from an endpoint not authorized for `claimed_peer` (rule 36a).
    /// Returns `true` if the harness supports injecting an unauthorized datagram.
    fn send_from_unauthorized(
        &mut self,
        _to: PeerId,
        _claimed_peer: PeerId,
        _bytes: &[u8],
    ) -> bool {
        false
    }
}

/// Runs contract test 18 against `harness`: intact framing up to `MAX_DATAGRAM`, oversize refusal,
/// `Up`/`Down` link events, sender authentication, and non-blocking idle polling.
pub fn transport(harness: &mut impl TransportHarness) {
    let p1 = PeerId(1);
    let p2 = PeerId(2);
    let p3 = PeerId(3);
    let mut map: BTreeMap<PeerId, Box<dyn Transport>> =
        harness.open(&[p1, p2, p3]).into_iter().collect();
    assert_eq!(
        map.len(),
        3,
        "harness must open one endpoint per requested peer"
    );
    let mut t1 = map.remove(&p1).expect("p1 endpoint");
    let mut t2 = map.remove(&p2).expect("p2 endpoint");
    let mut t3 = map.remove(&p3).expect("p3 endpoint");

    assert!(!t1.kind().is_empty());
    assert_eq!(t1.oversize_refused(), 0);

    // 1. Datagrams of 1 byte, 64 bytes, and MAX_DATAGRAM arrive intact, unmerged, unsplit, naming true sender.
    let small = vec![0x42u8];
    let medium: Vec<u8> = (0..64u8).collect();
    let max_pkt: Vec<u8> = (0..MAX_DATAGRAM).map(|i| (i % 251) as u8).collect();
    let from_p3 = b"hello-from-peer-3".to_vec();

    t1.send(p2, &small);
    t1.send(p2, &medium);
    t1.send(p2, &max_pkt);
    t3.send(p2, &from_p3);

    // 2. Oversize datagram (> MAX_DATAGRAM) is refused and counted, never delivered.
    let oversize = vec![0xEEu8; MAX_DATAGRAM + 1];
    t1.send(p2, &oversize);
    assert_eq!(t1.oversize_refused(), 1);

    let mut received = Vec::new();
    let (mut saw_up_p1, mut saw_up_p3) = (false, false);
    let (mut checked_p1, mut checked_p3) = (false, false);
    for _ in 0..20 {
        harness.advance_ms(20);
        let now = harness.now_ms();
        let before = received.len();
        t2.poll(now, &mut received);
        for ev in t2.take_link_events() {
            if ev == LinkEvent::Up(p1) {
                saw_up_p1 = true;
            }
            if ev == LinkEvent::Up(p3) {
                saw_up_p3 = true;
            }
        }
        for (from, _) in &received[before..] {
            if *from == p1 && !checked_p1 {
                assert!(
                    saw_up_p1,
                    "LinkEvent::Up(p1) must precede or accompany first delivery from p1"
                );
                checked_p1 = true;
            }
            if *from == p3 && !checked_p3 {
                assert!(
                    saw_up_p3,
                    "LinkEvent::Up(p3) must precede or accompany first delivery from p3"
                );
                checked_p3 = true;
            }
        }
        if received.len() >= 4 {
            break;
        }
    }

    assert!(
        checked_p1 && checked_p3,
        "expected deliveries from p1 and p3"
    );
    assert_eq!(
        received.len(),
        4,
        "expected 4 intact datagrams, got {}",
        received.len()
    );
    assert!(received.contains(&(p1, small)));
    assert!(received.contains(&(p1, medium)));
    assert!(received.contains(&(p1, max_pkt)));
    assert!(received.contains(&(p3, from_p3)));
    assert!(!received.iter().any(|(_, b)| b.len() > MAX_DATAGRAM));

    // 3. Unauthorized / spoofed source is not delivered as claimed_peer (rule 36a).
    let spoof = b"spoofed-payload";
    if harness.send_from_unauthorized(p2, p1, spoof) {
        received.clear();
        for _ in 0..5 {
            harness.advance_ms(20);
            t2.poll(harness.now_ms(), &mut received);
        }
        assert!(
            !received.iter().any(|(from, b)| *from == p1 && b == spoof),
            "spoofed datagram must not be delivered as claimed peer"
        );
    }

    // 4. Closing p3 produces LinkEvent::Down(p3).
    drop(t3);
    harness.close(p3);
    let mut saw_down = false;
    for _ in 0..20 {
        harness.advance_ms(20);
        t2.poll(harness.now_ms(), &mut received);
        if t2.take_link_events().contains(&LinkEvent::Down(p3)) {
            saw_down = true;
            break;
        }
    }
    assert!(saw_down, "expected LinkEvent::Down(p3) after closing p3");

    // 5. 1000 idle poll calls never block.
    received.clear();
    let now = harness.now_ms();
    for _ in 0..1000 {
        t2.poll(now, &mut received);
    }
}
