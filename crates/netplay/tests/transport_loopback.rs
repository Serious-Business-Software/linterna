//! Rollback netcode conformance test 18: Transport conformance suite for Loopback (rules 28, 36a, 50).

use netplay::PeerId;
use netplay::conformance::transport::{TransportHarness, transport};
use netplay::sim::{LinkModel, SimNet};
use netplay::transport::{Loopback, Transport};
use std::cell::RefCell;
use std::rc::Rc;

struct LoopbackHarness {
    sim: Rc<RefCell<SimNet>>,
}

impl LoopbackHarness {
    fn new(seed: u64, model: LinkModel) -> Self {
        let mut sim = SimNet::new(seed);
        sim.set_default_model(model);
        Self {
            sim: Rc::new(RefCell::new(sim)),
        }
    }
}

impl TransportHarness for LoopbackHarness {
    fn open(&mut self, peers: &[PeerId]) -> Vec<(PeerId, Box<dyn Transport>)> {
        peers
            .iter()
            .map(|&p| {
                (
                    p,
                    Box::new(Loopback::open(Rc::clone(&self.sim), p)) as Box<dyn Transport>,
                )
            })
            .collect()
    }

    fn close(&mut self, peer: PeerId) {
        self.sim.borrow_mut().remove_endpoint(peer);
    }

    fn advance_ms(&mut self, delta_ms: u64) {
        self.sim.borrow_mut().advance_ms(delta_ms);
    }

    fn now_ms(&self) -> u64 {
        self.sim.borrow().now_ms()
    }

    fn send_from_unauthorized(&mut self, to: PeerId, _claimed_peer: PeerId, bytes: &[u8]) -> bool {
        // An unregistered PeerId (not opened on SimNet) cannot inject datagrams into `to`.
        let outsider = PeerId(999);
        assert!(!self.sim.borrow().has_endpoint(outsider));
        let accepted = self.sim.borrow_mut().send(outsider, to, bytes.to_vec());
        assert!(!accepted);
        true
    }
}

#[test]
fn transport_conformance_loopback() {
    let mut perfect = LoopbackHarness::new(1, LinkModel::default());
    transport(&mut perfect);

    let mut delayed = LoopbackHarness::new(
        2,
        LinkModel {
            latency_ms: 25,
            jitter_ms: 5,
            ..LinkModel::default()
        },
    );
    transport(&mut delayed);
}
