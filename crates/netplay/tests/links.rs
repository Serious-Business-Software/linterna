//! RN-12a-1: Links transport router with per-peer routes, shared transports, send_group, and role updates.

use netplay::sim::SimNet;
use netplay::{Group, LinkEvent, LinkVia, Links, Loopback, PeerId, Role, Transport};
use std::cell::RefCell;
use std::rc::Rc;

type GroupLog = Rc<RefCell<Vec<(Group, Vec<u8>)>>>;
type PeerLog = Rc<RefCell<Vec<(PeerId, Vec<u8>)>>>;

struct CountingGroupTransport {
    group_sends: GroupLog,
    peer_sends: PeerLog,
    supports_group: bool,
}

impl Transport for CountingGroupTransport {
    fn send(&mut self, to: PeerId, bytes: &[u8]) {
        self.peer_sends.borrow_mut().push((to, bytes.to_vec()));
    }
    fn oversize_refused(&self) -> u64 {
        0
    }
    fn send_group(&mut self, group: Group, bytes: &[u8]) -> bool {
        if self.supports_group {
            self.group_sends.borrow_mut().push((group, bytes.to_vec()));
            true
        } else {
            false
        }
    }
    fn poll(&mut self, _now_ms: u64, _out: &mut Vec<(PeerId, Vec<u8>)>) {}
    fn take_link_events(&mut self) -> Vec<LinkEvent> {
        Vec::new()
    }
    fn kind(&self) -> &'static str {
        "relay"
    }
}

#[test]
fn links_routes_peers_groups_and_polls_all_transports() {
    let sim = Rc::new(RefCell::new(SimNet::new(12)));
    let p1 = PeerId(1);
    let p2 = PeerId(2);
    let p3 = PeerId(3);
    let mut t2 = Loopback::open(Rc::clone(&sim), p2);
    let mut t3 = Loopback::open(Rc::clone(&sim), p3);

    let mut links = Links::new();
    let lb_idx = links.add(
        p2,
        Role::Player,
        LinkVia::New(Box::new(Loopback::open(Rc::clone(&sim), p1))),
    );
    links.add(p3, Role::Watcher, LinkVia::Shared(lb_idx));

    // Loopback does not support send_group natively, so Links fans out only to Players (p2, not Watcher p3).
    links.send_group(Group::Players, b"for-players");
    let mut rx2 = Vec::new();
    let mut rx3 = Vec::new();
    t2.poll(10, &mut rx2);
    t3.poll(10, &mut rx3);
    assert_eq!(rx2, vec![(p1, b"for-players".to_vec())]);
    assert!(rx3.is_empty(), "watcher must not receive Group::Players");

    // Promote p3 to Player and send again.
    links.set_role(p3, Role::Player);
    links.send_group(Group::Players, b"now-both");
    rx2.clear();
    rx3.clear();
    t2.poll(20, &mut rx2);
    t3.poll(20, &mut rx3);
    assert_eq!(rx2, vec![(p1, b"now-both".to_vec())]);
    assert_eq!(rx3, vec![(p1, b"now-both".to_vec())]);

    // A transport supporting send_group gets ONE send_group call for shared peers rather than per-peer sends.
    let group_sends = Rc::new(RefCell::new(Vec::new()));
    let peer_sends = Rc::new(RefCell::new(Vec::new()));
    let relay = CountingGroupTransport {
        group_sends: Rc::clone(&group_sends),
        peer_sends: Rc::clone(&peer_sends),
        supports_group: true,
    };
    let mut relay_links = Links::new();
    let r_idx = relay_links.add(PeerId(10), Role::Player, LinkVia::New(Box::new(relay)));
    relay_links.add(PeerId(11), Role::Player, LinkVia::Shared(r_idx));
    relay_links.send_group(Group::Players, b"one-frame");
    assert_eq!(group_sends.borrow().len(), 1);
    assert!(peer_sends.borrow().is_empty());

    // Polling Links collects inbound datagrams from every held transport.
    t2.send(p1, b"reply-from-p2");
    let mut inbound = Vec::new();
    links.poll(30, &mut inbound);
    assert_eq!(inbound, vec![(p2, b"reply-from-p2".to_vec())]);
}
