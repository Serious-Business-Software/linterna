//! Inbound datagram framing, rule 36 role checks, and `Hello`/`Welcome`/`Refused` handshake (rules 18, 25, 36).

use crate::control::{ControlMessage, SenderKind, decode_control};
use crate::peer::{MAX_PENDING_PONGS, MatchEnd, Peer, Role};
use crate::reliable::ReliableChannel;
use crate::start::PROTOCOL_VERSION;
use crate::wire::{Datagram, decode_datagram};
use crate::{Fingerprint, HostSetup, PeerId, Roster, fingerprint};
use game::Game;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) struct HostHandshake {
    pub(crate) setup: HostSetup,
    pub(crate) fingerprint: Fingerprint,
    pub(crate) initial_members: Vec<(PeerId, u8)>,
    pub(crate) initial_roster: Roster,
    pub(crate) welcomed: BTreeSet<PeerId>,
    pub(crate) ready: BTreeMap<PeerId, Vec<(PeerId, u32)>>,
    pub(crate) wait_since_ms: Option<u64>,
}

pub(crate) struct JoinHandshake {
    pub(crate) welcome_fp: Option<Fingerprint>,
    pub(crate) welcome_params:
        Option<(serde_json::Value, u32, Option<game::launch::LaunchContext>)>,
}

pub(crate) fn fingerprint_mismatch_reason<G: Game>() -> String {
    format!(
        "this copy of {} plays differently from the host's: update both to the same version",
        G::NAME
    )
}

impl<G: Game> Peer<G> {
    pub(crate) fn count_hostile(&mut self, from: PeerId, now_ms: u64) {
        self.ensure_link_status(from, Role::Watcher);
        let silent = self.hostile.record(from, now_ms);
        if let Some(link) = self.status.links.get_mut(&from) {
            link.hostile_dropped = link.hostile_dropped.saturating_add(1);
            if silent {
                link.silent = true;
            }
        }
    }

    pub(crate) fn sender_kind(&self, from: PeerId) -> SenderKind {
        if from == self.host_id {
            return SenderKind::Host;
        }
        if let Some(ms) = &self.match_start {
            return if ms.roster.owned_mask(from) != 0 {
                SenderKind::SlotOwner
            } else {
                SenderKind::Watcher
            };
        }
        match self.status.links.get(&from).map(|l| l.role) {
            Some(Role::Player) => SenderKind::SlotOwner,
            _ => SenderKind::Watcher,
        }
    }

    /// Processes an incoming datagram from authenticated transport sender `from` (rules 25, 36, 36a).
    pub fn receive(&mut self, from: PeerId, bytes: &[u8], now_ms: u64) {
        let Ok((hdr, dg)) = decode_datagram(bytes) else {
            self.count_hostile(from, now_ms);
            return;
        };
        if hdr.match_id_low != (self.match_id as u32) || hdr.sender != from {
            self.count_hostile(from, now_ms);
            return;
        }
        match dg {
            Datagram::Segment(seg) => {
                if !self.is_priority_member(from)
                    && self.status.links.get(&from).is_some_and(|l| l.silent)
                {
                    self.count_hostile(from, now_ms);
                    return;
                }
                let mut delivered = Vec::new();
                let res = if let Some(ch) = self.channels.get_mut(&from) {
                    ch.receive(seg, now_ms, &mut delivered)
                } else {
                    let mut tmp = ReliableChannel::new();
                    let r = tmp.receive(seg, now_ms, &mut delivered);
                    if r.is_ok() {
                        self.ensure_link_status(from, Role::Watcher);
                        self.channels.insert(from, tmp);
                    }
                    r
                };
                if res.is_err() {
                    self.count_hostile(from, now_ms);
                }
                for raw in delivered {
                    self.handle_control_bytes(from, &raw, now_ms);
                }
            }
            Datagram::Ping { stamp }
                if self.pending_pongs.contains_key(&from)
                    || (self.pending_pongs.len() < MAX_PENDING_PONGS
                        && !self.status.links.get(&from).is_some_and(|l| l.silent)) =>
            {
                self.pending_pongs.insert(from, stamp);
            }
            Datagram::Pong { stamp } => {
                self.on_pong(from, stamp, now_ms);
            }
            Datagram::Inputs(dg) => {
                self.on_inputs(from, dg, now_ms);
            }
            Datagram::Confirmed(_) if from != self.host_id => {
                self.count_hostile(from, now_ms);
            }
            _ => {}
        }
    }

    fn handle_control_bytes(&mut self, from: PeerId, raw: &[u8], now_ms: u64) {
        let Ok(msg) = decode_control(raw) else {
            self.count_hostile(from, now_ms);
            return;
        };
        if !msg
            .kind()
            .allowed_senders()
            .permits(self.sender_kind(from), self.is_host)
        {
            self.count_hostile(from, now_ms);
            return;
        }
        match msg {
            ControlMessage::Hello { protocol, game, .. } if self.is_host => {
                self.on_hello(from, protocol, &game, now_ms);
            }
            ControlMessage::Welcome {
                config,
                seed,
                launch,
                start,
                ..
            } if !self.is_host => {
                self.on_welcome(config, seed, launch, start.map(|b| *b), now_ms);
            }
            ControlMessage::Refused { reason }
                if !self.is_host && self.match_start.is_none() && self.outcome.is_none() =>
            {
                self.outcome = Some(MatchEnd::Abandoned { reason });
            }
            ControlMessage::Ready {
                fingerprint: fp,
                rtt_ms,
            } if self.is_host => {
                self.on_ready(from, fp, rtt_ms);
            }
            ControlMessage::MatchStart(ms) if !self.is_host => {
                self.on_match_start(*ms, now_ms);
            }
            ControlMessage::Seat { slots, token, .. } if !self.is_host => {
                self.status.seat = Some((slots, token));
            }
            ControlMessage::Checksum { tick, hash } => {
                self.on_checksum(from, tick, hash, now_ms);
            }
            ControlMessage::Desync { tick, reason } => {
                self.on_desync_msg(tick, reason, now_ms);
            }
            ControlMessage::ReplayChunk { start_tick, hashes } => {
                self.on_replay_chunk(from, start_tick, hashes, now_ms);
            }
            ControlMessage::RecordDigest { blocks } => {
                self.on_record_digest(from, &blocks, now_ms);
            }
            _ => {}
        }
    }

    fn on_hello(&mut self, from: PeerId, protocol: u16, game: &str, now_ms: u64) {
        if self.outcome.is_some() {
            return;
        }
        // One answer per peer: the reply travels reliably, so a repeat only grows the send queue.
        if !self.hello_answered.insert(from) {
            self.count_hostile(from, now_ms);
            return;
        }
        if protocol != PROTOCOL_VERSION {
            self.send_control(
                from,
                &ControlMessage::Refused {
                    reason: format!(
                        "protocol version mismatch: got {protocol}, expected {PROTOCOL_VERSION}"
                    ),
                },
            );
            return;
        }
        if game != G::NAME {
            self.send_control(
                from,
                &ControlMessage::Refused {
                    reason: format!("game mismatch: got {game}, expected {}", G::NAME),
                },
            );
            return;
        }
        let Some(hs) = &mut self.host_hs else {
            return;
        };
        hs.welcomed.insert(from);
        let roster = self
            .match_start
            .as_ref()
            .map_or_else(|| hs.initial_roster.clone(), |ms| ms.roster.clone());
        let welcome = ControlMessage::Welcome {
            config: hs.setup.config.clone(),
            seed: hs.setup.seed,
            launch: hs.setup.launch.clone(),
            roster,
            start: self.match_start.clone().map(Box::new),
        };
        self.send_control(from, &welcome);
    }

    fn on_welcome(
        &mut self,
        config: serde_json::Value,
        seed: u32,
        launch: Option<game::launch::LaunchContext>,
        start: Option<crate::MatchStart>,
        now_ms: u64,
    ) {
        if self.match_start.is_some() || self.outcome.is_some() {
            return;
        }
        match fingerprint::<G>(config.clone(), seed, launch.clone()) {
            Ok(fp) => {
                if let Some(js) = &mut self.join_hs {
                    js.welcome_fp = Some(fp);
                    js.welcome_params = Some((config.clone(), seed, launch.clone()));
                }
                if let Some(ms) = start {
                    if ms.config != config || ms.seed != seed || ms.launch != launch {
                        self.count_hostile(self.host_id, now_ms);
                        return;
                    }
                    if ms.fingerprint != fp {
                        self.outcome = Some(MatchEnd::Abandoned {
                            reason: fingerprint_mismatch_reason::<G>(),
                        });
                    } else {
                        self.on_match_start(ms, now_ms);
                    }
                }
            }
            Err(e) => {
                self.outcome = Some(MatchEnd::Abandoned {
                    reason: e.to_string(),
                });
            }
        }
    }

    /// Returns the rules fingerprint computed from `Welcome` (joiner) or `HostSetup` (host).
    pub fn local_fingerprint(&self) -> Option<Fingerprint> {
        if let Some(hs) = &self.host_hs {
            Some(hs.fingerprint)
        } else {
            self.join_hs.as_ref().and_then(|j| j.welcome_fp)
        }
    }
}
