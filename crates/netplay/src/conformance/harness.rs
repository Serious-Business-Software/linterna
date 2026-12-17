//! Deterministic headless multi-peer match harness over [`SimNet`] (rules 50, 51).

use crate::peer::{Dest, MatchEnd, NetStatus, Peer, Role, Update};
use crate::sim::SimNet;
use crate::{DesyncReport, Group, MatchStart, PeerId, SlotInput};
use game::Game;
use game::replay::GameReplay;
use std::collections::BTreeMap;

/// Default simulated frame period in microseconds (60 Hz, rule 51).
pub const DEFAULT_FRAME_US: u64 = 16_667;

/// Type-erased peer interface so [`MatchHarness`] can host peers running different `Game` types (tests 21, 24).
pub trait HarnessPeer {
    fn me(&self) -> PeerId;
    fn receive(&mut self, from: PeerId, bytes: &[u8], now_ms: u64);
    fn update_with(
        &mut self,
        due_ticks: u32,
        now_ms: u64,
        sample: &mut dyn FnMut() -> Vec<SlotInput>,
    ) -> Update;
    fn drain(&mut self, out: &mut Vec<(Dest, Vec<u8>)>);
    fn status(&self) -> NetStatus;
    fn match_start(&self) -> Option<&MatchStart>;
    fn outcome(&self) -> Option<&MatchEnd>;
    fn desync_report(&self) -> Option<&DesyncReport>;
    fn record(&self) -> Option<GameReplay>;
    fn current_tick(&self) -> u32;
    fn confirmed(&self) -> Option<u32>;
}

impl<G: Game> HarnessPeer for Peer<G> {
    fn me(&self) -> PeerId {
        Peer::me(self)
    }
    fn receive(&mut self, from: PeerId, bytes: &[u8], now_ms: u64) {
        Peer::receive(self, from, bytes, now_ms);
    }
    fn update_with(
        &mut self,
        due_ticks: u32,
        now_ms: u64,
        sample: &mut dyn FnMut() -> Vec<SlotInput>,
    ) -> Update {
        Peer::update(self, due_ticks, now_ms, &mut |_| sample())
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
    fn desync_report(&self) -> Option<&DesyncReport> {
        Peer::desync_report(self)
    }
    fn record(&self) -> Option<GameReplay> {
        self.timeline().and_then(|tl| tl.record())
    }
    fn current_tick(&self) -> u32 {
        self.timeline().map_or(0, |tl| tl.current_tick())
    }
    fn confirmed(&self) -> Option<u32> {
        self.timeline().and_then(|tl| tl.confirmed())
    }
}

type InputFn = Box<dyn FnMut(u32) -> Vec<SlotInput>>;

struct PeerSlot {
    peer: Box<dyn HarnessPeer>,
    frame_us: u64,
    next_frame_us: u64,
    due_ticks: u32,
    script: Option<InputFn>,
    samples: u64,
    max_frame_samples: u32,
}

/// Drives `N` peers over a single deterministic [`SimNet`] with scripted frame schedules and local inputs.
pub struct MatchHarness {
    sim: SimNet,
    match_id: u64,
    peers: BTreeMap<PeerId, PeerSlot>,
    sent: Vec<(PeerId, u64, Vec<u8>)>,
    record_sent: bool,
}

impl MatchHarness {
    /// Creates an empty harness with a seeded [`SimNet`] and `match_id`.
    pub fn new(seed: u64, match_id: u64) -> Self {
        Self {
            sim: SimNet::new(seed),
            match_id,
            peers: BTreeMap::new(),
            sent: Vec::new(),
            record_sent: true,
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
                due_ticks: 1,
                script: None,
                samples: 0,
                max_frame_samples: 0,
            },
        );
    }

    /// Sets the scripted local input generator invoked once per new tick sampled by `peer`.
    pub fn set_script(&mut self, peer: PeerId, f: impl FnMut(u32) -> Vec<SlotInput> + 'static) {
        if let Some(slot) = self.peers.get_mut(&peer) {
            slot.script = Some(Box::new(f));
        }
    }

    /// Overrides the due ticks requested per frame for `peer` once started (default 1).
    pub fn set_due_ticks(&mut self, peer: PeerId, due: u32) {
        if let Some(slot) = self.peers.get_mut(&peer) {
            slot.due_ticks = due;
        }
    }

    /// Overrides the frame period in microseconds for `peer`.
    pub fn set_frame_us(&mut self, peer: PeerId, frame_us: u64) {
        if let Some(slot) = self.peers.get_mut(&peer) {
            slot.frame_us = frame_us.max(1);
        }
    }

    /// Enables or disables recording every sent datagram (disable for very long runs).
    pub fn set_record_sent(&mut self, on: bool) {
        self.record_sent = on;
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
    pub fn sent_datagrams(&self) -> &[(PeerId, u64, Vec<u8>)] {
        &self.sent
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
                let due = if slot.peer.match_start().is_some() {
                    slot.due_ticks
                } else {
                    0
                };
                let mut frame_samples = 0u32;
                let samples = &mut slot.samples;
                let script = &mut slot.script;
                let _ = slot.peer.update_with(due, now_ms, &mut || {
                    let tick = *samples as u32;
                    *samples += 1;
                    frame_samples += 1;
                    match script {
                        Some(f) => f(tick),
                        None => Vec::new(),
                    }
                });
                slot.max_frame_samples = slot.max_frame_samples.max(frame_samples);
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
            if self.record_sent {
                self.sent.push((pid, now_ms, bytes.clone()));
            }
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

    /// Steps peer frames until every peer has confirmed at least `target_ticks` ticks or `max_ms` elapses.
    pub fn run_until_confirmed(&mut self, target_ticks: u32, max_ms: u64) {
        let stop_us = self
            .sim
            .now_us()
            .saturating_add(max_ms.saturating_mul(1000));
        let want = target_ticks.saturating_sub(1);
        while !self.peers.is_empty() && self.sim.now_us() < stop_us {
            let done = self.peers.values().all(|s| {
                s.peer.outcome().is_some() || s.peer.confirmed().is_some_and(|c| c >= want)
            });
            if done {
                break;
            }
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
    pub fn desync_report(&self, peer: PeerId) -> Option<&DesyncReport> {
        self.peers[&peer].peer.desync_report()
    }
    pub fn record(&self, peer: PeerId) -> Option<GameReplay> {
        self.peers[&peer].peer.record()
    }
    pub fn current_tick(&self, peer: PeerId) -> u32 {
        self.peers[&peer].peer.current_tick()
    }
    pub fn confirmed(&self, peer: PeerId) -> Option<u32> {
        self.peers[&peer].peer.confirmed()
    }
    pub fn sample_count(&self, peer: PeerId) -> u64 {
        self.peers[&peer].samples
    }
    pub fn max_samples_in_one_frame(&self, peer: PeerId) -> u32 {
        self.peers[&peer].max_frame_samples
    }
}
