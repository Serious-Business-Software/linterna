//! `Ready` collection, 10-second start timeout, `Auto` delay resolution, `MatchStart`, and `Seat` tokens (rules 2, 4, 18).

use crate::control::ControlMessage;
use crate::peer::handshake::fingerprint_mismatch_reason;
use crate::peer::{MatchEnd, Peer, READY_DEFAULT_RTT_MS, Role, START_READY_TIMEOUT_MS};
use crate::start::{DelayPolicy, PROTOCOL_VERSION};
use crate::{Fingerprint, MatchStart, PeerId, Roster, Timeline, fingerprint};
use game::Game;
use std::collections::BTreeSet;

impl<G: Game> Peer<G> {
    /// Integer `Auto` input delay formula from rule 4:
    /// `clamp(ceil(max_rtt_ms * tick_rate / 2000) - prediction / 2, 1, 4)`.
    pub fn auto_input_delay(max_rtt_ms: u32, tick_rate: u32, prediction: u8) -> u8 {
        let half_rtt_ticks = (u64::from(max_rtt_ms) * u64::from(tick_rate)).div_ceil(2000);
        let p_half = u64::from(prediction / 2);
        half_rtt_ticks.saturating_sub(p_half).clamp(1, 4) as u8
    }

    pub(crate) fn on_ready(&mut self, from: PeerId, fp: Fingerprint, rtt_ms: Vec<(PeerId, u32)>) {
        if self.match_start.is_some() {
            return;
        }
        let Some(hs) = &mut self.host_hs else {
            return;
        };
        if !hs.welcomed.contains(&from) {
            return;
        }
        let wants_slots = hs
            .initial_members
            .iter()
            .any(|&(p, s)| p == from && p != self.me && s > 0);
        if !wants_slots {
            return;
        }
        if fp != hs.fingerprint {
            let msg = ControlMessage::Refused {
                reason: fingerprint_mismatch_reason::<G>(),
            };
            self.send_control(from, &msg);
            return;
        }
        hs.ready.insert(from, rtt_ms);
    }

    pub(crate) fn on_match_start(&mut self, ms: MatchStart, now_ms: u64) {
        if self.match_start.is_some() || self.outcome.is_some() {
            return;
        }
        if ms.match_id != self.match_id || ms.protocol != PROTOCOL_VERSION || ms.game != G::NAME {
            self.count_hostile(self.host_id, now_ms);
            return;
        }
        if let Some((cfg, seed, launch)) = self
            .join_hs
            .as_ref()
            .and_then(|j| j.welcome_params.as_ref())
            && (*cfg != ms.config || *seed != ms.seed || *launch != ms.launch)
        {
            self.count_hostile(self.host_id, now_ms);
            return;
        }
        let local_fp = match self.join_hs.as_ref().and_then(|j| j.welcome_fp) {
            Some(fp) => fp,
            None => match fingerprint::<G>(ms.config.clone(), ms.seed, ms.launch.clone()) {
                Ok(fp) => fp,
                Err(e) => {
                    self.outcome = Some(MatchEnd::Abandoned {
                        reason: e.to_string(),
                    });
                    return;
                }
            },
        };
        if local_fp != ms.fingerprint {
            self.outcome = Some(MatchEnd::Abandoned {
                reason: fingerprint_mismatch_reason::<G>(),
            });
            return;
        }
        let local_mask = ms.roster.owned_mask(self.me);
        match Timeline::<G>::new(&ms, local_mask) {
            Ok(tl) => {
                self.sync_links_to_roster(&ms.roster);
                self.status.input_delay = Some(ms.input_delay);
                self.match_start = Some(ms);
                self.timeline = Some(tl);
            }
            Err(e) => {
                self.outcome = Some(MatchEnd::Abandoned {
                    reason: e.to_string(),
                });
            }
        }
    }

    pub(crate) fn step_host_handshake(&mut self, now_ms: u64) {
        if !self.is_host || self.match_start.is_some() || self.outcome.is_some() {
            return;
        }
        let should_finalize = {
            let Some(hs) = &mut self.host_hs else {
                return;
            };
            let since = *hs.wait_since_ms.get_or_insert(now_ms);
            let all_ready = hs
                .initial_members
                .iter()
                .filter(|&&(p, s)| p != self.me && s > 0)
                .all(|&(p, _)| hs.ready.contains_key(&p));
            all_ready || now_ms.saturating_sub(since) >= START_READY_TIMEOUT_MS
        };
        if should_finalize {
            self.finalize_match_start();
        }
    }

    fn finalize_match_start(&mut self) {
        let Some(hs) = &mut self.host_hs else {
            return;
        };
        let ready_players: Vec<(PeerId, u8)> = hs
            .initial_members
            .iter()
            .copied()
            .filter(|&(p, s)| s > 0 && (p == self.me || hs.ready.contains_key(&p)))
            .collect();
        let ready_slots: usize = ready_players.iter().map(|&(_, s)| usize::from(s)).sum();
        if ready_slots < usize::from(hs.setup.netplay.min_players()) {
            self.outcome = Some(MatchEnd::Abandoned {
                reason: "Not enough players ready".into(),
            });
            return;
        }
        let Ok(roster) = Roster::start(self.me, &ready_players) else {
            self.outcome = Some(MatchEnd::Abandoned {
                reason: "invalid roster".into(),
            });
            return;
        };
        let ready_vec: Vec<PeerId> = ready_players
            .iter()
            .map(|&(p, _)| p)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let delay = match hs.setup.delay {
            DelayPolicy::Fixed(d) => d,
            DelayPolicy::Auto => {
                let mut max_rtt = 0u32;
                let pair_rtt = |src: PeerId, dst: PeerId| -> Option<u32> {
                    if src == self.me {
                        self.status.links.get(&dst).and_then(|l| l.rtt_ms)
                    } else {
                        hs.ready
                            .get(&src)
                            .and_then(|v| v.iter().find(|&&(p, _)| p == dst).map(|&(_, r)| r))
                    }
                };
                for i in 0..ready_vec.len() {
                    for j in (i + 1)..ready_vec.len() {
                        let (a, b) = (ready_vec[i], ready_vec[j]);
                        let pair_max = match (pair_rtt(a, b), pair_rtt(b, a)) {
                            (Some(x), Some(y)) => x.max(y),
                            (Some(x), None) | (None, Some(x)) => x,
                            (None, None) => READY_DEFAULT_RTT_MS,
                        };
                        max_rtt = max_rtt.max(pair_max);
                    }
                }
                Self::auto_input_delay(max_rtt, G::TICK_RATE, hs.setup.prediction)
            }
        };
        let ms = MatchStart {
            match_id: self.match_id,
            game: G::NAME.to_string(),
            config: hs.setup.config.clone(),
            seed: hs.setup.seed,
            launch: hs.setup.launch.clone(),
            roster: roster.clone(),
            input_delay: delay,
            prediction: hs.setup.prediction,
            checksum_every: hs.setup.checksum_every,
            fingerprint: hs.fingerprint,
            protocol: PROTOCOL_VERSION,
        };
        let Ok(tl) = Timeline::<G>::new(&ms, roster.owned_mask(self.me)) else {
            self.outcome = Some(MatchEnd::Abandoned {
                reason: "failed to initialize host timeline".into(),
            });
            return;
        };
        let mut seats = Vec::new();
        for &(pid, _) in &ready_players {
            let tok = (hs.setup.random)();
            let mask = roster.owned_mask(pid);
            if pid == self.me {
                self.status.seat = Some((mask, tok));
            } else {
                seats.push((pid, mask, tok));
            }
        }
        let welcomed: Vec<PeerId> = hs.welcomed.iter().copied().collect();
        self.sync_links_to_roster(&roster);
        self.status.input_delay = Some(delay);
        self.match_start = Some(ms.clone());
        self.timeline = Some(tl);
        let start_msg = ControlMessage::MatchStart(Box::new(ms));
        for pid in welcomed {
            self.send_control(pid, &start_msg);
        }
        for (pid, slots, token) in seats {
            self.send_control(
                pid,
                &ControlMessage::Seat {
                    slots,
                    token,
                    roster: roster.clone(),
                },
            );
        }
    }

    fn sync_links_to_roster(&mut self, roster: &Roster) {
        let owners: BTreeSet<PeerId> = roster
            .slots
            .iter()
            .flatten()
            .copied()
            .filter(|&p| p != self.me)
            .collect();
        for &owner in &owners {
            self.ensure_link(owner, Role::Player);
            if let Some(link) = self.status.links.get_mut(&owner)
                && link.role != Role::Player
            {
                link.role = Role::Player;
                self.pending_roles.push((owner, Role::Player));
            }
        }
        for (&peer, link) in &mut self.status.links {
            if peer != self.me && !owners.contains(&peer) && link.role == Role::Player {
                link.role = Role::Watcher;
                self.pending_roles.push((peer, Role::Watcher));
            }
        }
    }
}
