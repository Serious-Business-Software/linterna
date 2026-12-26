//! Deterministic per-tick input merge and prediction (rollback netcode rules 9 and 10).

use crate::SlotInput;
use game::{Inputs, MouseInput, NetInputs, PlayerInput, UiAction};

/// Builds a tick's [`Inputs`] from each slot's input and the presence mask (rule 9), with `ui` left `None`, and
/// the UI candidates of the present slots in ascending slot order for `game::session::prepare_inputs` to check
/// against the pre-tick state. Pure.
pub fn merge(slots: &[SlotInput; 4], present: u8) -> (Inputs, Vec<(usize, UiAction)>) {
    let present = present & 0b1111;
    let mut players = [PlayerInput::default(); 4];
    let mut aim = [None; 4];
    let mut pointers = [None; 4];
    let mut candidates = Vec::new();

    for (slot, raw) in slots.iter().enumerate() {
        if (present & (1 << slot)) == 0 {
            continue;
        }
        let clean = raw.clamped();
        players[slot] = clean.player;
        aim[slot] = clean.aim;
        pointers[slot] = clean.pointer;
        if let Some(action) = clean.ui {
            candidates.push((slot, action));
        }
    }

    let inputs = Inputs {
        players,
        mouse: pointers[0],
        aim,
        ui: None,
        net: Some(NetInputs {
            present,
            ui_player: 0,
            pointers,
        }),
        signal: None,
        motion: None,
        fingers: [None; 5],
        face: None,
        crank: None,
    };
    (inputs, candidates)
}

/// The input a slot is predicted to have on the tick after `last` (rule 10). Pure.
///
/// Repeats axis, buttons, aim, and pointer position and buttons; clears `ui` and sets pointer `wheel` to 0.
pub fn predict(last: &SlotInput) -> SlotInput {
    let clean = last.clamped();
    SlotInput {
        player: clean.player,
        aim: clean.aim,
        pointer: clean.pointer.map(|p| MouseInput { wheel: 0, ..p }),
        ui: None,
    }
}
