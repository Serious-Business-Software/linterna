//! The shared replay walker (replay-queries contract, rule 4): re-runs a replay file's inputs from tick 0 and checks
//! every tick's hash, then its events, against the recording. `verify` and `query` both walk with it.

use super::{Progress, error, open_replay, run_ticks, supported};
use crate::{AgentError, DynSession, ErrorCode, GameEntry, MAX_SEEK_TICK};
use fixed::StateHash;
use game::probe::ProbeLog;
use game::replay::GameReplay;

/// Where a re-run first left its recording: the 0-based index of the input whose step differed (`verify`'s `tick`;
/// the state it led to is tick `index + 1`), and `"hash"` or `"events"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Divergence {
    pub index: u32,
    pub what: &'static str,
}

/// Re-runs `replay` on `entry`'s game from tick 0 with its config, seed and launch context, unrecorded (so a long
/// walk holds one tick's events, not the whole run), at most `MAX_SEEK_TICK` ticks. It calls `on_tick` with the
/// session at tick 0, then again after each step whose hash and events match the recording (the session's `tick()` is
/// the state tick); `Ok(false)` ends the walk early and an error ends it with that error. Returns the first
/// divergence, or `None` when every tick walked matched. Progress and cancels are as `verify`'s: a report every
/// `REPORT_EVERY` ticks and at the end, and a cancel check before every step.
///
/// The replay is checked before anything runs: a supported version, equal numbers of inputs, hashes and events
/// (`replay`), at most `MAX_SEEK_TICK` ticks (`limit`) and every recorded hash well formed (`replay`).
pub fn walk_replay(
    entry: &GameEntry,
    replay: &GameReplay,
    progress: &dyn Progress,
    mut on_tick: impl FnMut(&dyn DynSession) -> Result<bool, AgentError>,
) -> Result<Option<Divergence>, AgentError> {
    walk(
        entry,
        replay,
        progress,
        &mut ProbeLog::new(),
        false,
        |s, _| on_tick(s),
    )
}

/// Like [`walk_replay`], stepping with `log` so the game's probes reach its filters (replay-queries rule 9), and
/// handing the log to `on_tick` after each step to take what the probes left and set which filters still list.
pub fn walk_replay_probed(
    entry: &GameEntry,
    replay: &GameReplay,
    progress: &dyn Progress,
    log: &mut ProbeLog,
    on_tick: impl FnMut(&dyn DynSession, &mut ProbeLog) -> Result<bool, AgentError>,
) -> Result<Option<Divergence>, AgentError> {
    walk(entry, replay, progress, log, true, on_tick)
}

fn walk(
    entry: &GameEntry,
    replay: &GameReplay,
    progress: &dyn Progress,
    log: &mut ProbeLog,
    probed: bool,
    mut on_tick: impl FnMut(&dyn DynSession, &mut ProbeLog) -> Result<bool, AgentError>,
) -> Result<Option<Divergence>, AgentError> {
    supported(replay)?;
    let total = replay.inputs.len();
    if replay.hashes.len() != total || replay.events.len() != total {
        let message = "inputs, hashes and events have different lengths".to_string();
        return Err(error(ErrorCode::Replay, message));
    }
    if total > MAX_SEEK_TICK as usize {
        let message = format!("verify of {total} ticks is over the limit of {MAX_SEEK_TICK}");
        return Err(error(ErrorCode::Limit, message));
    }
    let hashes = (replay.hashes.iter().enumerate())
        .map(|(t, h)| {
            StateHash::from_hex(h).ok_or_else(|| {
                let message = format!("hashes[{t}] is not 16 hex digits");
                error(ErrorCode::Replay, message)
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut session = open_replay(entry, replay)?;
    session.stop_recording();
    if !on_tick(&*session, log)? {
        return Ok(None);
    }
    let (mut found, mut failed) = (None, None);
    run_ticks(session.as_mut(), total as u32, progress, |s, t| {
        let i = t as usize;
        let hash = match probed {
            true => s.step_probed(&replay.inputs[i], log),
            false => s.step(&replay.inputs[i]),
        };
        if hash != hashes[i] {
            found = Some(Divergence {
                index: t,
                what: "hash",
            });
        } else if s.last_events() != replay.events[i] {
            found = Some(Divergence {
                index: t,
                what: "events",
            });
        }
        if found.is_some() {
            return false;
        }
        match on_tick(&*s, log) {
            Ok(go_on) => go_on,
            Err(e) => {
                failed = Some(e);
                false
            }
        }
    })?;
    match failed {
        Some(e) => Err(e),
        None => Ok(found),
    }
}
