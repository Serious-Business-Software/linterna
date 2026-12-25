//! Confirmed replay export, session reconstruction and slot conflict comparison (rules 12, 22).

use crate::SlotInput;
use fixed::StateHash;
use game::launch::LaunchContext;
use game::replay::{EventRecord, GAME_REPLAY_LAUNCH_VERSION, GAME_REPLAY_VERSION, GameReplay};
use game::session::{Session, SessionError};
use game::{Event, EventPositions, EventPositions3d, Game, Inputs, UiAction};
use std::collections::BTreeMap;

/// Checks whether a pruned confirmed tick's recorded input for `slot` matches `clean`.
/// Compares the raw clamped `UiAction` against `confirmed_ui` so canonicalized or unaccepted UI actions match
/// identically to the unpruned `known` map. Returns `None` if `tick` is not in the held confirmed history.
pub(super) fn matches_confirmed_slot(
    start_tick: u32,
    confirmed_inputs: &[Inputs],
    confirmed_ui: &BTreeMap<(u32, usize), UiAction>,
    slot: usize,
    tick: u32,
    clean: SlotInput,
) -> Option<bool> {
    let idx = tick.checked_sub(start_tick)? as usize;
    let rec = confirmed_inputs.get(idx)?;
    if !rec.connected(slot) {
        return Some(true);
    }
    let expected_ui = confirmed_ui.get(&(tick, slot)).copied();
    Some(
        clean.player == rec.players[slot]
            && clean.aim == rec.aim[slot]
            && clean.pointer == rec.pointer(slot)
            && clean.ui == expected_ui,
    )
}

/// Builds a standard [`GameReplay`] matching `Session::record` byte for byte (rule 12, 22).
pub(super) fn build_replay<G: Game>(
    config: &serde_json::Value,
    seed: u32,
    launch: &Option<LaunchContext>,
    inputs: &[Inputs],
    hashes: &[StateHash],
    events: &[(Vec<Event>, EventPositions, EventPositions3d)],
) -> GameReplay {
    GameReplay {
        version: match launch {
            Some(_) => GAME_REPLAY_LAUNCH_VERSION,
            None => GAME_REPLAY_VERSION,
        },
        game: G::NAME.to_string(),
        config: config.clone(),
        seed,
        inputs: inputs.to_vec(),
        hashes: hashes.iter().map(|h| h.to_hex()).collect(),
        events: events
            .iter()
            .map(|(ev, _, _)| ev.iter().map(EventRecord::from).collect())
            .collect(),
        event_positions: events
            .iter()
            .enumerate()
            .filter(|(_, (_, pos, _))| !pos.is_empty())
            .map(|(index, (_, pos, _))| (index as u32, pos.clone()))
            .collect(),
        event_positions_3d: events
            .iter()
            .enumerate()
            .filter(|(_, (_, _, pos3))| !pos3.is_empty())
            .map(|(index, (_, _, pos3))| (index as u32, pos3.clone()))
            .collect(),
        launch: launch.clone(),
        // Netplay never runs with content until lane N (rule 27).
        content: None,
    }
}

/// Re-simulates the confirmed inputs into a fresh [`Session`] from tick 0.
pub(super) fn build_session<G: Game>(
    config: &serde_json::Value,
    seed: u32,
    launch: &Option<LaunchContext>,
    inputs: &[Inputs],
    snapshot_every: u32,
) -> Result<Session<G>, SessionError> {
    let mut session =
        Session::<G>::from_json_launched(config.clone(), seed, launch.clone(), snapshot_every)?;
    for input in inputs {
        session.step(input);
    }
    Ok(session)
}
