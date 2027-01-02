//! The match half of `OnlineMatch`: starting the peer from the room's `starting` frame and driving it each frame.

use super::{OPPONENT_GONE_MS, OnlineMatch, OnlinePhase};
use crate::links::LinkVia;
use crate::peer::{JoinRole, MatchEnd, NetStatus, Peer, Role, RoomMember, Update};
use crate::start::{DEFAULT_CHECKSUM_EVERY, DEFAULT_PREDICTION, HostSetup};
use crate::{LinkEvent, PeerId, SlotInput};
use fixed::StateHash;
use game::Game;
use game::replay::GameReplay;

impl<G: Game> OnlineMatch<G> {
    pub(super) fn play(
        &mut self,
        now_ms: u64,
        elapsed_ns: u64,
        sample: &mut dyn FnMut(&G::State) -> Vec<SlotInput>,
    ) -> Update {
        let Some(peer) = self.peer.as_mut() else {
            return Update::default();
        };
        let mut inbox = Vec::new();
        self.links.poll(now_ms, &mut inbox);
        for (from, bytes) in inbox {
            peer.receive(from, &bytes, now_ms);
        }
        for event in self.links.take_link_events() {
            match event {
                LinkEvent::Down(p) => _ = self.down_since.entry(p).or_insert(now_ms),
                LinkEvent::Up(p) => _ = self.down_since.remove(&p),
                LinkEvent::Failed(_) => {}
            }
            peer.link(event, now_ms);
        }
        let due = match peer.match_start() {
            Some(ms) => {
                if !self.prediction_set {
                    self.prediction_set = true;
                    self.clock.set_prediction(ms.prediction);
                }
                self.clock.advance(elapsed_ns, self.stalled)
            }
            None => 0,
        };
        let update = peer.update(due, now_ms, sample);
        self.clock
            .consume(update.ticks_run, update.slowed, update.stalled);
        self.stalled = update.stalled;
        for &(p, role) in &update.roles {
            self.links.set_role(p, role);
        }
        let mut out = Vec::new();
        peer.drain(&mut out);
        for (dest, bytes) in out {
            self.links.send_dest(dest, &bytes);
        }
        if let Some(end) = &update.ended {
            self.end(describe(end));
        } else if self
            .down_since
            .values()
            .any(|&t| now_ms >= t + OPPONENT_GONE_MS)
        {
            self.end("the other player left".into());
        }
        update
    }

    pub(super) fn begin(&mut self, match_id: u64, members: Vec<RoomMember>) {
        // The relay's link events restart at `starting` with `Up` for each starting member (see `RelayTransport`).
        let mut shared = None;
        for m in members.iter().filter(|m| m.peer != self.me) {
            let role = if m.slots > 0 {
                Role::Player
            } else {
                Role::Watcher
            };
            let via = match shared {
                Some(idx) => LinkVia::Shared(idx),
                None => LinkVia::New(Box::new(self.client.transport())),
            };
            shared = Some(self.links.add(m.peer, role, via));
        }
        let peer = if self.is_host {
            let Some(opts) = self.opts.take() else {
                return self.end("the match options were already used".into());
            };
            let setup = HostSetup {
                config: opts.config,
                seed: opts.seed,
                launch: None,
                delay: opts.delay,
                prediction: DEFAULT_PREDICTION,
                checksum_every: DEFAULT_CHECKSUM_EVERY,
                netplay: G::NETPLAY,
                random: opts.random,
            };
            let slots: Vec<(PeerId, u8)> = members.iter().map(|m| (m.peer, m.slots)).collect();
            Peer::host(setup, match_id, self.me, &slots).map_err(|e| e.to_string())
        } else {
            Ok(Peer::join(
                match_id,
                self.host,
                self.me,
                JoinRole::Start,
                &members,
            ))
        };
        match peer {
            Ok(peer) => {
                self.peer = Some(peer);
                self.members = members;
                self.phase = OnlinePhase::Playing;
            }
            Err(e) => self.end(e),
        }
    }

    /// The protocol status (round trips, rollbacks, waiting) once the match has begun.
    pub fn status(&self) -> Option<NetStatus> {
        self.peer.as_ref().map(Peer::status)
    }

    /// The state to draw: the speculative state of the current tick (rule 43).
    pub fn state(&self) -> Option<&G::State> {
        self.timeline().map(crate::Timeline::state)
    }

    /// The current tick and the newest confirmed tick.
    pub fn ticks(&self) -> Option<(u32, Option<u32>)> {
        self.timeline()
            .map(|tl| (tl.current_tick(), tl.confirmed()))
    }

    /// The confirmed state's hash after `tick`, once confirmed.
    pub fn confirmed_hash(&self, tick: u32) -> Option<StateHash> {
        self.timeline().and_then(|tl| tl.confirmed_hash(tick))
    }

    /// The desync report, after a desync ended the match (rule 24).
    pub fn desync_report(&self) -> Option<&crate::DesyncReport> {
        self.peer.as_ref().and_then(Peer::desync_report)
    }

    /// Drains newly confirmed presentation events in tick order.
    pub fn take_confirmed_events(&mut self) -> Vec<crate::TickEventsAt> {
        self.peer
            .as_mut()
            .map_or_else(Vec::new, Peer::take_confirmed_events)
    }

    /// The confirmed history as a replay.
    pub fn record(&self) -> Option<GameReplay> {
        self.timeline().and_then(crate::Timeline::record)
    }

    /// The local slots this member owns, as a bit mask (rule 11).
    pub fn owned_mask(&self) -> u8 {
        let start = self.peer.as_ref().and_then(Peer::match_start);
        start.map_or(0, |ms| ms.roster.owned_mask(self.me))
    }

    fn timeline(&self) -> Option<&crate::Timeline<G>> {
        self.peer.as_ref().and_then(Peer::timeline)
    }
}

fn describe(end: &MatchEnd) -> String {
    match end {
        MatchEnd::Ended { reason } => format!("ended: {reason}"),
        MatchEnd::Left => "left".into(),
        MatchEnd::Abandoned { reason } => format!("abandoned: {reason}"),
        MatchEnd::Desync { tick, reason } => format!("desync at tick {tick}: {reason}"),
    }
}
