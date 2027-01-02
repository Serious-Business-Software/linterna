//! Sans-IO match protocol engine for one peer (rules 2, 4, 17–25, 36).

mod checksum;
mod desync_exchange;
mod guard;
mod handshake;
mod inputs;
mod ping;
mod start_match;
mod sync;
pub mod types;

pub use types::{
    DESYNC_EXCHANGE_TIMEOUT_MS, Dest, ENGINE_VERSION, HANDSHAKE_PING_INTERVAL_MS, HOSTILE_LIMIT,
    HOSTILE_WINDOW_MS, JoinRole, KEEPALIVE_INTERVAL_MS, LinkCaps, MAX_DATAGRAMS_PER_SEC,
    MAX_INPUT_DATAGRAMS_PER_SEC, MAX_SPECTATOR_DATAGRAMS_PER_SEC, MatchEnd, NetStatus,
    PeerLinkStatus, READY_DEFAULT_RTT_MS, READY_PING_SAMPLES, READY_PING_TIMEOUT_MS, RTT_WINDOW,
    Role, RoomMember, STALL_WAITING_TICKS, START_READY_TIMEOUT_MS, Update,
};

use crate::control::{ControlMessage, encode_control};
use crate::peer::checksum::ChecksumState;
use crate::peer::guard::{HostileTracker, SendBudget};
use crate::peer::handshake::{HostHandshake, JoinHandshake};
use crate::peer::inputs::InputExchange;
use crate::peer::ping::PingState;
use crate::peer::sync::TimeSync;
use crate::reliable::ReliableChannel;
use crate::start::{
    DelayPolicy, MAX_CHECKSUM_EVERY, MAX_INPUT_DELAY, MAX_PREDICTION, MIN_CHECKSUM_EVERY,
    PROTOCOL_VERSION,
};
use crate::wire::{Datagram, Header, encode_datagram};
use crate::{
    HostSetup, LinkEvent, MatchStart, NetError, PeerId, Roster, SlotInput, TickEventsAt, Timeline,
    fingerprint,
};
use game::Game;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub(crate) const MAX_PENDING_PONGS: usize = 64;

/// Sans-IO protocol state machine for one member of a match.
pub struct Peer<G: Game> {
    pub(crate) match_id: u64,
    pub(crate) host_id: PeerId,
    pub(crate) me: PeerId,
    pub(crate) is_host: bool,
    pub(crate) host_hs: Option<HostHandshake>,
    pub(crate) join_hs: Option<JoinHandshake>,
    pub(crate) pings: PingState,
    pub(crate) inputs: InputExchange,
    pub(crate) sync: TimeSync,
    pub(crate) checksums: ChecksumState,
    pub(crate) hostile: HostileTracker,
    /// Peers whose `Hello` was answered: a repeat is counted hostile, never answered again.
    pub(crate) hello_answered: BTreeSet<PeerId>,
    pub(crate) budget: SendBudget,
    pub(crate) engine_version: String,
    pub(crate) channels: BTreeMap<PeerId, ReliableChannel>,
    pub(crate) pending_bulk: BTreeMap<PeerId, VecDeque<Vec<u8>>>,
    pub(crate) pending_pongs: BTreeMap<PeerId, u32>,
    pub(crate) pending_roles: Vec<(PeerId, Role)>,
    pub(crate) outbox: Vec<(Dest, Vec<u8>)>,
    pub(crate) match_start: Option<MatchStart>,
    pub(crate) timeline: Option<Timeline<G>>,
    pub(crate) room_members: Vec<RoomMember>,
    pub(crate) status: NetStatus,
    pub(crate) outcome: Option<MatchEnd>,
}

impl<G: Game> Peer<G> {
    /// Creates the match host, applying `G::online_config`, checking limits, and computing its fingerprint (rules 2, 18).
    pub fn host(
        mut setup: HostSetup,
        match_id: u64,
        me: PeerId,
        members: &[(PeerId, u8)],
    ) -> Result<Self, NetError> {
        validate_host_setup(&setup)?;
        let parsed: G::Config = serde_json::from_value(setup.config)
            .map_err(|e| NetError::Config(format!("invalid game config: {e}")))?;
        setup.config = serde_json::to_value(G::online_config(parsed))
            .map_err(|e| NetError::Config(format!("failed to serialize online_config: {e}")))?;
        let fp = fingerprint::<G>(setup.config.clone(), setup.seed, setup.launch.clone())?;
        let players: Vec<(PeerId, u8)> = members.iter().copied().filter(|&(_, s)| s > 0).collect();
        let total: usize = players.iter().map(|&(_, s)| usize::from(s)).sum();
        if total < usize::from(setup.netplay.min_players())
            || total > usize::from(setup.netplay.max_players())
        {
            return Err(NetError::Config(format!(
                "requested {total} slots outside {}..={}",
                setup.netplay.min_players(),
                setup.netplay.max_players()
            )));
        }
        let roster = Roster::start(me, &players)?;
        let mut peer = Self::base(match_id, me, me, true);
        for &(pid, slots) in members {
            if pid != me && !pid.is_reserved() {
                let role = if slots > 0 {
                    Role::Player
                } else {
                    Role::Watcher
                };
                peer.ensure_link(pid, role);
            }
        }
        peer.host_hs = Some(HostHandshake {
            setup,
            fingerprint: fp,
            initial_members: members.to_vec(),
            initial_roster: roster,
            welcomed: BTreeSet::new(),
            ready: BTreeMap::new(),
            wait_since_ms: None,
        });
        Ok(peer)
    }

    /// Creates a joining or spectating peer and queues `Hello` to `host` (rule 18).
    pub fn join(
        match_id: u64,
        host: PeerId,
        me: PeerId,
        role: JoinRole,
        members: &[RoomMember],
    ) -> Self {
        let mut peer = Self::base(match_id, host, me, false);
        peer.room_members = members.to_vec();
        peer.join_hs = Some(JoinHandshake {
            welcome_fp: None,
            welcome_params: None,
        });
        peer.pings = PingState::new(Some(role));
        peer.ensure_link(host, Role::Player);
        for m in members {
            if m.peer != me && !m.peer.is_reserved() {
                let r = if m.slots > 0 {
                    Role::Player
                } else {
                    Role::Watcher
                };
                peer.ensure_link(m.peer, r);
            }
        }
        peer.queue_hello();
        peer
    }

    /// Overrides the engine version advertised in `Hello` before the first update (test 21).
    pub fn with_engine_version(mut self, version: impl Into<String>) -> Self {
        if !self.is_host {
            self.engine_version = version.into();
            self.channels.insert(self.host_id, ReliableChannel::new());
            self.queue_hello();
        }
        self
    }

    /// Builds an already-started peer resumed from a confirmed `state` at `tick` (rules 24, 39).
    pub fn resumed(
        ms: MatchStart,
        me: PeerId,
        tick: u32,
        state: G::State,
    ) -> Result<Self, NetError> {
        let local_mask = ms.roster.owned_mask(me);
        let mut tl = Timeline::<G>::resumed(&ms, local_mask, tick, state)?;
        let delay = u32::from(ms.input_delay);
        for t in tick..tick.saturating_add(delay) {
            let present = ms.roster.present_at(t);
            for s in 0..4 {
                if (present & (1 << s)) != 0 {
                    tl.add_input(s, t, SlotInput::default())?;
                }
            }
        }
        let mut peer = Self::base(ms.match_id, ms.roster.host, me, ms.roster.host == me);
        for owner in ms.roster.slots.iter().flatten().copied() {
            if owner != me {
                peer.ensure_link(owner, Role::Player);
            }
        }
        peer.status.input_delay = Some(ms.input_delay);
        peer.match_start = Some(ms);
        peer.timeline = Some(tl);
        Ok(peer)
    }

    fn base(match_id: u64, host_id: PeerId, me: PeerId, is_host: bool) -> Self {
        Self {
            match_id,
            host_id,
            me,
            is_host,
            host_hs: None,
            join_hs: None,
            pings: PingState::new(None),
            inputs: InputExchange::default(),
            sync: TimeSync::default(),
            checksums: ChecksumState::default(),
            hostile: HostileTracker::default(),
            hello_answered: BTreeSet::new(),
            budget: SendBudget::default(),
            engine_version: ENGINE_VERSION.to_string(),
            channels: BTreeMap::new(),
            pending_bulk: BTreeMap::new(),
            pending_pongs: BTreeMap::new(),
            pending_roles: Vec::new(),
            outbox: Vec::new(),
            match_start: None,
            timeline: None,
            room_members: Vec::new(),
            status: NetStatus::default(),
            outcome: None,
        }
    }

    fn queue_hello(&mut self) {
        self.send_control(
            self.host_id,
            &ControlMessage::Hello {
                protocol: PROTOCOL_VERSION,
                engine_version: self.engine_version.clone(),
                game: G::NAME.to_string(),
            },
        );
    }

    pub(crate) fn ensure_link_status(&mut self, peer: PeerId, role: Role) {
        self.status
            .links
            .entry(peer)
            .or_insert_with(|| PeerLinkStatus {
                peer,
                role,
                connected: true,
                rtt_ms: None,
                advantage: 0,
                last_tick_heard: None,
                acked_tick: None,
                waiting: false,
                dropped: false,
                silent: false,
                hostile_dropped: 0,
            });
    }

    pub(crate) fn ensure_link(&mut self, peer: PeerId, role: Role) {
        self.channels.entry(peer).or_default();
        self.ensure_link_status(peer, role);
    }

    pub(crate) fn send_control(&mut self, to: PeerId, msg: &ControlMessage) {
        if let Ok(bytes) = encode_control(msg) {
            if msg.kind().is_binary() {
                self.pending_bulk.entry(to).or_default().push_back(bytes);
            } else {
                let _ = self.channels.entry(to).or_default().send(bytes);
            }
        }
    }

    pub(crate) fn queue_datagram(&mut self, dest: Dest, dg: Datagram, now_ms: u64) -> bool {
        let hdr = Header {
            protocol: PROTOCOL_VERSION,
            kind: dg.kind(),
            flags: 0,
            match_id_low: self.match_id as u32,
            sender: self.me,
        };
        let Ok(bytes) = encode_datagram(&hdr, &dg) else {
            return false;
        };
        if !self.budget.try_take_total(now_ms) {
            return false;
        }
        self.outbox.push((dest, bytes));
        true
    }

    /// Processes a transport link event (rule 28).
    pub fn link(&mut self, event: LinkEvent, _now_ms: u64) {
        match event {
            LinkEvent::Up(p) => {
                self.ensure_link(p, Role::Watcher);
                if let Some(l) = self.status.links.get_mut(&p) {
                    l.connected = true;
                }
            }
            LinkEvent::Down(p) => {
                if let Some(l) = self.status.links.get_mut(&p) {
                    l.connected = false;
                }
            }
            LinkEvent::Failed(reason) => {
                if self.outcome.is_none() {
                    self.outcome = Some(MatchEnd::Abandoned { reason });
                }
            }
        }
    }

    pub fn room_members(&mut self, members: &[RoomMember]) {
        self.room_members = members.to_vec();
    }

    pub fn lobby_lost(&mut self) {
        self.status.lobby_lost = true;
    }

    /// Advances protocol timers and queues outgoing datagrams in rule 17 priority order.
    pub fn update(
        &mut self,
        due_ticks: u32,
        now_ms: u64,
        sample: &mut dyn FnMut(&G::State) -> Vec<SlotInput>,
    ) -> Update {
        // Priority 1: match Inputs (<= 60/s, within 200/s total).
        let (ticks_run, reran, slowed, stalled) = self.step_match_inputs(due_ticks, now_ms, sample);
        // Priority 2: handshake, checksums/desync, and reliable control segments.
        self.step_host_handshake(now_ms);
        self.step_checksums(now_ms);
        self.flush_reliable(now_ms);
        // Priority 4 (after spectator stream): bulk chunks, pending pongs, and pre-start pings.
        self.flush_bulk(now_ms);
        self.flush_pongs(now_ms);
        self.step_prestart_pings(now_ms);
        Update {
            ticks_run,
            reran,
            slowed,
            stalled,
            roles: std::mem::take(&mut self.pending_roles),
            ended: self.outcome.clone(),
            ..Update::default()
        }
    }

    pub(crate) fn is_priority_member(&self, peer: PeerId) -> bool {
        if peer == self.host_id {
            return true;
        }
        if let Some(ms) = &self.match_start {
            return ms.roster.owned_mask(peer) != 0;
        }
        self.status
            .links
            .get(&peer)
            .is_some_and(|l| l.role == Role::Player)
    }

    fn ordered_reliable_peers<I: IntoIterator<Item = PeerId>>(&self, iter: I) -> Vec<PeerId> {
        let mut members = Vec::new();
        let mut others = Vec::new();
        for peer in iter {
            if self.is_priority_member(peer) {
                members.push(peer);
            } else if !self.status.links.get(&peer).is_some_and(|l| l.silent) {
                others.push(peer);
            }
        }
        members.extend(others);
        members
    }

    pub(crate) fn flush_reliable(&mut self, now_ms: u64) {
        let peers = self.ordered_reliable_peers(self.channels.keys().copied());
        for peer in peers {
            let rem = self.budget.remaining_total(now_ms);
            if rem == 0 {
                break;
            }
            let rtt = self
                .status
                .links
                .get(&peer)
                .and_then(|l| l.rtt_ms)
                .map_or(50, u64::from);
            let mut segs = Vec::new();
            if let Some(ch) = self.channels.get_mut(&peer) {
                ch.poll_outgoing_capped(now_ms, rtt, rem, &mut segs);
            }
            for seg in segs {
                if !self.queue_datagram(Dest::Peer(peer), Datagram::Segment(seg), now_ms) {
                    break;
                }
            }
        }
    }

    fn flush_bulk(&mut self, now_ms: u64) {
        let peers = self.ordered_reliable_peers(self.pending_bulk.keys().copied());
        for peer in peers {
            let rem = self.budget.remaining_total(now_ms);
            if rem == 0 {
                break;
            }
            let rtt = self
                .status
                .links
                .get(&peer)
                .and_then(|l| l.rtt_ms)
                .map_or(50, u64::from);
            let mut segs = Vec::new();
            {
                let ch = self.channels.entry(peer).or_default();
                if ch.pending_count() == 0
                    && let Some(q) = self.pending_bulk.get_mut(&peer)
                    && let Some(bytes) = q.pop_front()
                {
                    let _ = ch.send(bytes);
                }
                ch.poll_outgoing_capped(now_ms, rtt, rem, &mut segs);
            }
            if self.pending_bulk.get(&peer).is_some_and(VecDeque::is_empty) {
                self.pending_bulk.remove(&peer);
            }
            for seg in segs {
                if !self.queue_datagram(Dest::Peer(peer), Datagram::Segment(seg), now_ms) {
                    break;
                }
            }
        }
    }

    fn flush_pongs(&mut self, now_ms: u64) {
        while self.budget.remaining_total(now_ms) > 0 {
            let Some((peer, stamp)) = self.pending_pongs.pop_first() else {
                break;
            };
            let _ = self.queue_datagram(Dest::Peer(peer), Datagram::Pong { stamp }, now_ms);
        }
    }

    pub fn drain(&mut self, out: &mut Vec<(Dest, Vec<u8>)>) {
        out.append(&mut self.outbox);
    }
    pub fn status(&self) -> NetStatus {
        self.status.clone()
    }
    pub fn timeline(&self) -> Option<&Timeline<G>> {
        self.timeline.as_ref()
    }
    pub fn take_events(&mut self) -> (Vec<TickEventsAt>, Vec<TickEventsAt>) {
        match &mut self.timeline {
            Some(tl) => (tl.take_events(), tl.take_confirmed_events()),
            None => (Vec::new(), Vec::new()),
        }
    }
    pub(crate) fn take_confirmed_events(&mut self) -> Vec<TickEventsAt> {
        self.timeline
            .as_mut()
            .map_or_else(Vec::new, Timeline::take_confirmed_events)
    }
    pub fn leave(&mut self, _now_ms: u64) {
        if self.outcome.is_none() {
            self.outcome = Some(MatchEnd::Left);
        }
    }
    pub fn outcome(&self) -> Option<&MatchEnd> {
        self.outcome.as_ref()
    }
    pub fn match_start(&self) -> Option<&MatchStart> {
        self.match_start.as_ref()
    }
    pub fn me(&self) -> PeerId {
        self.me
    }
    pub fn host_id(&self) -> PeerId {
        self.host_id
    }
}

fn validate_host_setup(setup: &HostSetup) -> Result<(), NetError> {
    if !setup.netplay.is_on() {
        return Err(NetError::Config("netplay is off for this game".into()));
    }
    if setup.prediction > MAX_PREDICTION
        || !(MIN_CHECKSUM_EVERY..=MAX_CHECKSUM_EVERY).contains(&setup.checksum_every)
    {
        return Err(NetError::Config(
            "prediction or checksum_every out of range".into(),
        ));
    }
    if let DelayPolicy::Fixed(d) = setup.delay
        && (d > MAX_INPUT_DELAY || d.saturating_add(setup.prediction) == 0)
    {
        return Err(NetError::Config("invalid input_delay/prediction".into()));
    }
    Ok(())
}
