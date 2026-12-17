//! Unreliable datagram `Transport` trait, `LinkEvent`, `Group`, and in-memory `Loopback` (rules 28, 31, 36a).

use crate::PeerId;
use crate::sim::SimNet;
use crate::wire::MAX_DATAGRAM;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

/// Link state changes reported by a [`Transport`] (rule 28).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkEvent {
    Up(PeerId),
    Down(PeerId),
    Failed(String),
}

/// Logical recipient groups for one-to-many relay sends (rule 31).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    /// Every other member of the room (`0xFFFF`).
    Members,
    /// Every other member that joined as a player (`0xFFFE`).
    Players,
    /// Every spectator (`0xFFFD`).
    Spectators,
}

impl Group {
    /// Reserved 16-bit relay destination id for this group (rule 31).
    pub const fn relay_id(self) -> u16 {
        match self {
            Self::Members => 0xFFFF,
            Self::Players => 0xFFFE,
            Self::Spectators => 0xFFFD,
        }
    }
}

/// Unreliable, unordered datagrams to the other members of one match (rules 25 to 28). Non-blocking; polled.
/// The `PeerId` a transport reports for a datagram is authenticated by the transport (rule 36a).
pub trait Transport {
    /// At most [`MAX_DATAGRAM`] (1200) bytes. Never blocks; may drop. A larger datagram is not sent and is counted.
    fn send(&mut self, to: PeerId, bytes: &[u8]);
    /// Datagrams refused by `send` or `send_group` for being over `MAX_DATAGRAM`, since the transport opened.
    fn oversize_refused(&self) -> u64;
    /// One datagram to a group of the room's members (rule 31). A transport that cannot address groups returns
    /// `false` and `Links` sends to each member of the group on it instead.
    fn send_group(&mut self, _group: Group, _bytes: &[u8]) -> bool {
        false
    }
    /// Every datagram that arrived since the last call, in arrival order. `now_ms` is the caller's clock.
    fn poll(&mut self, now_ms: u64, out: &mut Vec<(PeerId, Vec<u8>)>);
    /// Link changes since the last call: a peer became reachable, unreachable, or the transport failed.
    fn take_link_events(&mut self) -> Vec<LinkEvent>;
    /// What this transport is, for the status overlay and the record (`"loopback"`, `"udp"`, `"relay"`, `"webrtc"`).
    fn kind(&self) -> &'static str;
}

/// In-memory [`Transport`] endpoint backed by a shared [`SimNet`] (rule 28).
pub struct Loopback {
    sim: Rc<RefCell<SimNet>>,
    me: PeerId,
    oversize_refused: u64,
    seen_up: BTreeSet<PeerId>,
    closed: BTreeSet<PeerId>,
    link_events: Vec<LinkEvent>,
}

impl Loopback {
    /// Registers `me` on `sim` and returns its [`Loopback`] transport endpoint.
    pub fn open(sim: Rc<RefCell<SimNet>>, me: PeerId) -> Self {
        sim.borrow_mut().add_endpoint(me);
        Self {
            sim,
            me,
            oversize_refused: 0,
            seen_up: BTreeSet::new(),
            closed: BTreeSet::new(),
            link_events: Vec::new(),
        }
    }

    /// This endpoint's peer id.
    pub fn peer_id(&self) -> PeerId {
        self.me
    }

    /// Closes this endpoint on the underlying [`SimNet`].
    pub fn close(&mut self) {
        self.sim.borrow_mut().remove_endpoint(self.me);
    }

    fn refresh_links(&mut self, current: &BTreeSet<PeerId>) {
        for &peer in current {
            self.closed.remove(&peer);
            if self.seen_up.insert(peer) {
                self.link_events.push(LinkEvent::Up(peer));
            }
        }
        let gone: Vec<PeerId> = self
            .seen_up
            .iter()
            .copied()
            .filter(|p| !current.contains(p))
            .collect();
        for peer in gone {
            self.seen_up.remove(&peer);
            self.closed.insert(peer);
            self.link_events.push(LinkEvent::Down(peer));
        }
    }
}

impl Transport for Loopback {
    fn send(&mut self, to: PeerId, bytes: &[u8]) {
        if bytes.len() > MAX_DATAGRAM {
            self.oversize_refused = self.oversize_refused.saturating_add(1);
            return;
        }
        let _ = self.sim.borrow_mut().send(self.me, to, bytes.to_vec());
    }

    fn oversize_refused(&self) -> u64 {
        self.oversize_refused
    }

    fn poll(&mut self, now_ms: u64, out: &mut Vec<(PeerId, Vec<u8>)>) {
        let (current, delivered) = {
            let mut sim = self.sim.borrow_mut();
            sim.advance_to_us(now_ms.saturating_mul(1000));
            let current: BTreeSet<PeerId> = sim.endpoints().filter(|&p| p != self.me).collect();
            let mut delivered = Vec::new();
            sim.deliver(self.me, &mut delivered);
            (current, delivered)
        };
        for (from, bytes) in delivered {
            if from != self.me
                && (current.contains(&from) || !self.closed.contains(&from))
                && self.seen_up.insert(from)
            {
                self.link_events.push(LinkEvent::Up(from));
            }
            out.push((from, bytes));
        }
        self.refresh_links(&current);
    }

    fn take_link_events(&mut self) -> Vec<LinkEvent> {
        std::mem::take(&mut self.link_events)
    }

    fn kind(&self) -> &'static str {
        "loopback"
    }
}
