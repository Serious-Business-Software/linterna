//! Determinism verification under forced rollbacks (rollback netcode rule 8).

use crate::start::{DEFAULT_CHECKSUM_EVERY, MAX_PREDICTION, PROTOCOL_VERSION};
use crate::{Fingerprint, InputScript, MatchStart, PeerId, Roster, Timeline, merge};
use fixed::StateHash;
use game::session::Session;
use game::{Event, EventPositions, EventPositions3d, Game};

/// Why [`sync_test`] failed (rollback netcode rule 8).
#[derive(thiserror::Error, Debug, Clone, PartialEq, Eq)]
pub enum SyncFailure {
    #[error("invalid sync_test setup: {0}")]
    Setup(String),
    #[error("sync_test diverged at tick {tick}: {what} differed")]
    Diverged {
        tick: u32,
        /// `"hash"` or `"events"`.
        what: &'static str,
    },
}

/// Detailed reason [`sync_test_detailed`] failed, including the first differing event index and slot/id.
#[derive(thiserror::Error, Debug, Clone, PartialEq, Eq)]
pub enum SyncDetail {
    #[error("invalid sync_test setup: {0}")]
    Setup(String),
    #[error(
        "sync_test diverged at tick {tick}: hash differed (expected {expected:?}, actual {actual:?})"
    )]
    HashDiverged {
        tick: u32,
        expected: StateHash,
        actual: Option<StateHash>,
    },
    #[error(
        "sync_test diverged at tick {tick}: events differed at index {event_index} (slot/id {slot_or_id:?})"
    )]
    EventsDiverged {
        tick: u32,
        event_index: usize,
        slot_or_id: Option<u32>,
    },
}

impl SyncDetail {
    /// Converts to the compact [`SyncFailure`] returned by [`sync_test`].
    pub fn into_failure(self) -> SyncFailure {
        match self {
            Self::Setup(msg) => SyncFailure::Setup(msg),
            Self::HashDiverged { tick, .. } => SyncFailure::Diverged { tick, what: "hash" },
            Self::EventsDiverged { tick, .. } => SyncFailure::Diverged {
                tick,
                what: "events",
            },
        }
    }
}

/// Runs `G` through [`Timeline`] with forced rollbacks of `depth` ticks on every tick and checks every confirmed
/// tick's state hash and events against a straight [`Session`] on the same merged inputs (rule 8).
pub fn sync_test<G: Game>(
    config: serde_json::Value,
    seed: u32,
    ticks: u32,
    depth: u32,
    script: &InputScript,
) -> Result<(), SyncFailure> {
    sync_test_detailed::<G>(config, seed, ticks, depth, script).map_err(SyncDetail::into_failure)
}

/// Like [`sync_test`], returning the first differing event index and slot/id (or expected/actual hash).
pub fn sync_test_detailed<G: Game>(
    config: serde_json::Value,
    seed: u32,
    ticks: u32,
    depth: u32,
    script: &InputScript,
) -> Result<(), SyncDetail> {
    if depth > u32::from(MAX_PREDICTION) {
        return Err(SyncDetail::Setup(format!(
            "rollback depth {depth} exceeds maximum prediction window {MAX_PREDICTION}"
        )));
    }

    // Baseline straight run on the exact four-slot merged inputs.
    let mut plain = Session::<G>::from_json(config.clone(), seed, u32::MAX)
        .map_err(|e| SyncDetail::Setup(e.to_string()))?;
    let mut plain_hashes: Vec<StateHash> = Vec::with_capacity(ticks as usize);
    let mut plain_events: Vec<(Vec<Event>, EventPositions, EventPositions3d)> =
        Vec::with_capacity(ticks as usize);
    for tick in 0..ticks {
        let slots = script.slots_at(tick);
        let (merged, _) = merge(&slots, 0b1111);
        plain_hashes.push(plain.step(&merged));
        plain_events.push((
            plain.events().to_vec(),
            plain.event_positions().clone(),
            plain.event_positions_3d().clone(),
        ));
    }

    let host = PeerId(1);
    let roster = Roster::start(host, &[(host, 4)]).map_err(|e| SyncDetail::Setup(e.to_string()))?;
    let start = MatchStart {
        match_id: 0,
        game: G::NAME.to_string(),
        config,
        seed,
        launch: None,
        roster,
        input_delay: 0,
        prediction: depth.max(1) as u8,
        checksum_every: DEFAULT_CHECKSUM_EVERY,
        fingerprint: Fingerprint::default(),
        protocol: PROTOCOL_VERSION,
    };
    let mut tl = Timeline::<G>::new(&start, 0).map_err(|e| SyncDetail::Setup(e.to_string()))?;
    let mut confirmed_events: Vec<(u32, Vec<Event>, EventPositions, EventPositions3d)> =
        Vec::with_capacity(ticks as usize);

    if depth == 0 {
        for tick in 0..ticks {
            let slots = script.slots_at(tick);
            for (slot, input) in slots.into_iter().enumerate() {
                tl.add_input(slot, tick, input)
                    .map_err(|e| SyncDetail::Setup(e.to_string()))?;
            }
            tl.advance_to(tick + 1, &mut |_| Vec::new());
            drain_confirmed(&mut tl, &mut confirmed_events);
        }
    } else {
        for tick in 0..ticks {
            let slots = script.slots_at(tick);
            for (slot, input) in slots.into_iter().take(3).enumerate() {
                tl.add_input(slot, tick, input)
                    .map_err(|e| SyncDetail::Setup(e.to_string()))?;
            }
            tl.advance_to(tick + 1, &mut |_| Vec::new());
            if tick + 1 >= depth {
                let confirm_tick = tick + 1 - depth;
                tl.force_rollback_from(confirm_tick)
                    .map_err(|e| SyncDetail::Setup(e.to_string()))?;
                tl.add_input(3, confirm_tick, script.at(confirm_tick, 3))
                    .map_err(|e| SyncDetail::Setup(e.to_string()))?;
                tl.advance_to(tl.current_tick(), &mut |_| Vec::new());
                drain_confirmed(&mut tl, &mut confirmed_events);
            }
        }
        let next_unconfirmed = ticks.saturating_sub(depth.saturating_sub(1));
        for tick in next_unconfirmed..ticks {
            tl.force_rollback_from(tick)
                .map_err(|e| SyncDetail::Setup(e.to_string()))?;
            tl.add_input(3, tick, script.at(tick, 3))
                .map_err(|e| SyncDetail::Setup(e.to_string()))?;
            tl.advance_to(tl.current_tick(), &mut |_| Vec::new());
            drain_confirmed(&mut tl, &mut confirmed_events);
        }
    }

    for tick in 0..ticks {
        let idx = tick as usize;
        let actual_hash = tl.confirmed_hash(tick);
        if actual_hash != Some(plain_hashes[idx]) {
            return Err(SyncDetail::HashDiverged {
                tick,
                expected: plain_hashes[idx],
                actual: actual_hash,
            });
        }
        let Some((t, evs, pos, pos3)) = confirmed_events.get(idx) else {
            return Err(SyncDetail::EventsDiverged {
                tick,
                event_index: 0,
                slot_or_id: plain_events[idx].0.first().map(|e| e.id),
            });
        };
        if *t != tick {
            return Err(SyncDetail::EventsDiverged {
                tick,
                event_index: 0,
                slot_or_id: plain_events[idx].0.first().map(|e| e.id),
            });
        }
        if let Some((event_index, slot_or_id)) = first_event_diff(
            &plain_events[idx].0,
            &plain_events[idx].1,
            &plain_events[idx].2,
            evs,
            pos,
            pos3,
        ) {
            return Err(SyncDetail::EventsDiverged {
                tick,
                event_index,
                slot_or_id,
            });
        }
    }
    Ok(())
}

fn first_event_diff(
    expected_evs: &[Event],
    expected_pos: &EventPositions,
    expected_pos3: &EventPositions3d,
    actual_evs: &[Event],
    actual_pos: &EventPositions,
    actual_pos3: &EventPositions3d,
) -> Option<(usize, Option<u32>)> {
    let common = expected_evs.len().min(actual_evs.len());
    for i in 0..common {
        if expected_evs[i] != actual_evs[i] {
            return Some((i, Some(expected_evs[i].id)));
        }
    }
    if expected_evs.len() != actual_evs.len() {
        let id = expected_evs
            .get(common)
            .or_else(|| actual_evs.get(common))
            .map(|e| e.id);
        return Some((common, id));
    }
    if expected_pos != actual_pos {
        for (i, ev) in expected_evs.iter().enumerate() {
            if expected_pos.get(&i) != actual_pos.get(&i) {
                return Some((i, Some(ev.id)));
            }
        }
        return Some((0, expected_evs.first().map(|e| e.id)));
    }
    if expected_pos3 != actual_pos3 {
        for (i, ev) in expected_evs.iter().enumerate() {
            if expected_pos3.get(&i) != actual_pos3.get(&i) {
                return Some((i, Some(ev.id)));
            }
        }
        return Some((0, expected_evs.first().map(|e| e.id)));
    }
    None
}

fn drain_confirmed<G: Game>(
    tl: &mut Timeline<G>,
    out: &mut Vec<(u32, Vec<Event>, EventPositions, EventPositions3d)>,
) {
    for ev in tl.take_confirmed_events() {
        out.push((ev.tick, ev.events, ev.positions, ev.positions_3d));
    }
}
