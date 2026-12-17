//! Deterministic headless multi-peer match harness over [`SimNet`] (rules 50, 51).

use crate::peer::{Dest, MatchEnd, NetStatus, Peer, Role, Update};
use crate::sim::SimNet;
use crate::{Group, MatchStart, PeerId, SlotInput};
use game::Game;
use std::collections::BTreeMap;

/// Default simulated frame period in microseconds (60 Hz, rule 51).
pub const DEFAULT_FRAME_US: u64 = 16_667;

/// Type-erased peer interface so [`MatchHarness`] can host peers running different `Game` types (test 21, 24).
pub trait HarnessPeer {
    fn me(&self) -> PeerId;
    fn receive(&mut self, from: PeerId, bytes: &[u8], now_ms: u64);
    fn update_idle(&mut self, due_ticks: u32, now_ms: u64) -> Update;
    fn drain(&mut self, out: &mut Vec<(Dest, Vec<u8>)>);
    fn status(&self) -> NetStatus;
    fn match_start(&self) -> Option<&MatchStart>;
    fn outcome(&self) -> Option<&MatchEnd>;
}

impl<G: Game> HarnessPeer for Peer<G> {
    fn me(&self) -> PeerId {
        Peer::me(self)
    }
    fn receive(&mut self, from: PeerId, bytes: &[u8], now_ms: u64) {
        Peer::receive(self, from, bytes, now_ms);
    }
    fn update_idle(&mut self, due_ticks: u32, now_ms: u64) -> Update {
        Peer::update(self, due_ticks, now_ms, &mut |_| Vec::<SlotInput>::new())
    }
    fn drain(&mut self, out: &mut Vec<(Dest, Vec<u8>)>) {
        Peer::drain(self, out);
    }
    fn status(&self) -> NetStatus {
        Peer::status(self)
    }
    fn match_start(&self) -> Option<&MatchStart> {
        Peer::match_start(self)
    }
    fn outcome(&self) -> Option<&MatchEnd> {
        Peer::outcome(self)
    }
}

struct PeerSlot {
    peer: Box<dyn HarnessPeer>,
    frame_us: u64,
    next_frame_us: u64,
}

/// Drives `N` peers over a single deterministic [`SimNet`] with scripted frame schedules.
pub struct MatchHarness {
    sim: SimNet,
    match_id: u64,
    peers: BTreeMap<PeerId, PeerSlot>,
}

impl MatchHarness {
    /// Creates an empty harness with a seeded [`SimNet`] and `match_id`.
    pub fn new(seed: u64, match_id: u64) -> Self {
        Self {
            sim: SimNet::new(seed),
            match_id,
            peers: BTreeMap::new(),
        }
    }

    /// Registers a peer at the default 60 Hz frame period (`16_667` us).
    pub fn add_peer<G: Game + 'static>(&mut self, peer: Peer<G>) {
        let id = peer.me();
        self.sim.add_endpoint(id);
        self.peers.insert(
            id,
            PeerSlot {
                peer: Box::new(peer),
                frame_us: DEFAULT_FRAME_US,
                next_frame_us: 0,
            },
        );
    }

    /// Overrides the frame period in microseconds for `peer`.
    pub fn set_frame_us(&mut self, peer: PeerId, frame_us: u64) {
        if let Some(slot) = self.peers.get_mut(&peer) {
            slot.frame_us = frame_us.max(1);
        }
    }

    pub fn match_id(&self) -> u64 {
        self.match_id
    }

    pub fn sim(&self) -> &SimNet {
        &self.sim
    }

    pub fn sim_mut(&mut self) -> &mut SimNet {
        &mut self.sim
    }

    /// Advances the virtual clock to the next scheduled peer frame, delivers inbox datagrams, updates, and sends.
    pub fn step_next_frame(&mut self) {
        let Some((pid, target_us)) = self
            .peers
            .iter()
            .min_by_key(|&(&id, s)| (s.next_frame_us, id))
            .map(|(&id, s)| (id, s.next_frame_us))
        else {
            return;
        };
        self.sim.advance_to_us(target_us);
        let now_ms = self.sim.now_ms();
        let mut inbox = Vec::new();
        self.sim.deliver(pid, &mut inbox);
        let mut outbox = Vec::new();
        if let Some(slot) = self.peers.get_mut(&pid) {
            for (from, bytes) in inbox {
                slot.peer.receive(from, &bytes, now_ms);
            }
            if !self.sim.is_frozen(pid) {
                let _ = slot.peer.update_idle(0, now_ms);
            }
            slot.peer.drain(&mut outbox);
            slot.next_frame_us = target_us.saturating_add(slot.frame_us);
        }
        let recipients: Vec<(PeerId, Role)> = self
            .peers
            .iter()
            .filter(|&(&id, _)| id != pid)
            .map(|(&id, slot)| {
                let role = slot.peer.match_start().map_or(Role::Player, |ms| {
                    if ms.roster.owned_mask(id) != 0 {
                        Role::Player
                    } else {
                        Role::Watcher
                    }
                });
                (id, role)
            })
            .collect();
        for (dest, bytes) in outbox {
            match dest {
                Dest::Peer(to) => {
                    let _ = self.sim.send(pid, to, bytes);
                }
                Dest::Group(group) => {
                    for &(to, role) in &recipients {
                        let send = match group {
                            Group::Members => true,
                            Group::Players => role == Role::Player,
                            Group::Spectators => role == Role::Watcher,
                        };
                        if send {
                            let _ = self.sim.send(pid, to, bytes.clone());
                        }
                    }
                }
            }
        }
    }

    /// Steps peer frames until virtual time has advanced by `duration_ms` milliseconds.
    pub fn run_ms(&mut self, duration_ms: u64) {
        let stop_us = self
            .sim
            .now_us()
            .saturating_add(duration_ms.saturating_mul(1000));
        while !self.peers.is_empty() && self.sim.now_us() < stop_us {
            self.step_next_frame();
        }
    }

    pub fn status(&self, peer: PeerId) -> NetStatus {
        self.peers[&peer].peer.status()
    }

    pub fn match_start(&self, peer: PeerId) -> Option<&MatchStart> {
        self.peers[&peer].peer.match_start()
    }

    pub fn outcome(&self, peer: PeerId) -> Option<&MatchEnd> {
        self.peers[&peer].peer.outcome()
    }
}
