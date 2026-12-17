//! Determinism verification under forced rollbacks (rollback netcode rule 8).

use crate::start::{DEFAULT_CHECKSUM_EVERY, MAX_PREDICTION, PROTOCOL_VERSION};
use crate::{Fingerprint, InputScript, MatchStart, PeerId, Roster, Timeline, merge};
use fixed::StateHash;
use game::session::Session;
use game::{Event, EventPositions, Game};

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

/// Runs `G` through [`Timeline`] with forced rollbacks of `depth` ticks on every tick and checks every confirmed
/// tick's state hash and events against a straight [`Session`] on the same merged inputs (rule 8).
pub fn sync_test<G: Game>(
    config: serde_json::Value,
    seed: u32,
    ticks: u32,
    depth: u32,
    script: &InputScript,
) -> Result<(), SyncFailure> {
    if depth > u32::from(MAX_PREDICTION) {
        return Err(SyncFailure::Setup(format!(
            "rollback depth {depth} exceeds maximum prediction window {MAX_PREDICTION}"
        )));
    }

    // Baseline straight run on the exact four-slot merged inputs.
    let mut plain = Session::<G>::from_json(config.clone(), seed, u32::MAX)
        .map_err(|e| SyncFailure::Setup(e.to_string()))?;
    let mut plain_hashes: Vec<StateHash> = Vec::with_capacity(ticks as usize);
    let mut plain_events: Vec<(Vec<Event>, EventPositions)> = Vec::with_capacity(ticks as usize);
    for tick in 0..ticks {
        let slots = script.slots_at(tick);
        let (merged, _) = merge(&slots, 0b1111);
        plain_hashes.push(plain.step(&merged));
        plain_events.push((plain.events().to_vec(), plain.event_positions().clone()));
    }

    let host = PeerId(1);
    let roster =
        Roster::start(host, &[(host, 4)]).map_err(|e| SyncFailure::Setup(e.to_string()))?;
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
    let mut tl = Timeline::<G>::new(&start, 0).map_err(|e| SyncFailure::Setup(e.to_string()))?;
    let mut confirmed_events: Vec<(u32, Vec<Event>, EventPositions)> =
        Vec::with_capacity(ticks as usize);

    if depth == 0 {
        for tick in 0..ticks {
            let slots = script.slots_at(tick);
            for (slot, input) in slots.into_iter().enumerate() {
                tl.add_input(slot, tick, input)
                    .map_err(|e| SyncFailure::Setup(e.to_string()))?;
            }
            tl.advance_to(tick + 1, &mut |_| Vec::new());
            drain_confirmed(&mut tl, &mut confirmed_events);
        }
    } else {
        for tick in 0..ticks {
            let slots = script.slots_at(tick);
            for (slot, input) in slots.into_iter().take(3).enumerate() {
                tl.add_input(slot, tick, input)
                    .map_err(|e| SyncFailure::Setup(e.to_string()))?;
            }
            tl.advance_to(tick + 1, &mut |_| Vec::new());
            if tick + 1 >= depth {
                let confirm_tick = tick + 1 - depth;
                tl.force_rollback_from(confirm_tick)
                    .map_err(|e| SyncFailure::Setup(e.to_string()))?;
                tl.add_input(3, confirm_tick, script.at(confirm_tick, 3))
                    .map_err(|e| SyncFailure::Setup(e.to_string()))?;
                tl.advance_to(tl.current_tick(), &mut |_| Vec::new());
                drain_confirmed(&mut tl, &mut confirmed_events);
            }
        }
        let next_unconfirmed = ticks.saturating_sub(depth.saturating_sub(1));
        for tick in next_unconfirmed..ticks {
            tl.force_rollback_from(tick)
                .map_err(|e| SyncFailure::Setup(e.to_string()))?;
            tl.add_input(3, tick, script.at(tick, 3))
                .map_err(|e| SyncFailure::Setup(e.to_string()))?;
            tl.advance_to(tl.current_tick(), &mut |_| Vec::new());
            drain_confirmed(&mut tl, &mut confirmed_events);
        }
    }

    for tick in 0..ticks {
        let idx = tick as usize;
        if tl.confirmed_hash(tick) != Some(plain_hashes[idx]) {
            return Err(SyncFailure::Diverged { tick, what: "hash" });
        }
        let events_match = confirmed_events.get(idx).is_some_and(|(t, evs, pos)| {
            *t == tick && *evs == plain_events[idx].0 && *pos == plain_events[idx].1
        });
        if !events_match {
            return Err(SyncFailure::Diverged {
                tick,
                what: "events",
            });
        }
    }
    Ok(())
}

fn drain_confirmed<G: Game>(
    tl: &mut Timeline<G>,
    out: &mut Vec<(u32, Vec<Event>, EventPositions)>,
) {
    for ev in tl.take_confirmed_events() {
        out.push((ev.tick, ev.events, ev.positions));
    }
}
