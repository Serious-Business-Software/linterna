//! Keyboard to game inputs: W/A/S/D, Space and Shift (the action button) for player 1, the arrows and Enter for
//! player 2.

use game::{Inputs, buttons};
use winit::keyboard::KeyCode;

/// The axis for a pair of opposite keys: 0 when both or neither are held, so neither key wins (and a key that is
/// still "held" after the window lost focus cannot bias the move once `GameKeys::clear` has run).
pub fn axis_from_keys(neg: bool, pos: bool) -> i8 {
    i8::from(pos) - i8::from(neg)
}

/// Which game keys are held: up, down and start for each of the two players, then left and right for each, then
/// player 1's action.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GameKeys {
    held: [bool; 11],
}

impl GameKeys {
    /// Records a press or release; false when `code` is not a game key.
    pub fn press(&mut self, code: KeyCode, down: bool) -> bool {
        let i = match code {
            KeyCode::KeyW => 0,
            KeyCode::KeyS => 1,
            KeyCode::Space => 2,
            KeyCode::ArrowUp => 3,
            KeyCode::ArrowDown => 4,
            KeyCode::Enter | KeyCode::NumpadEnter => 5,
            KeyCode::KeyA => 6,
            KeyCode::KeyD => 7,
            KeyCode::ArrowLeft => 8,
            KeyCode::ArrowRight => 9,
            KeyCode::ShiftLeft | KeyCode::ShiftRight => 10,
            _ => return false,
        };
        self.held[i] = down;
        true
    }

    /// Releases everything, for when the window loses focus and the release events will never arrive.
    pub fn clear(&mut self) {
        self.held = [false; 11];
    }

    pub fn inputs(&self) -> Inputs {
        let mut inputs = Inputs::default();
        for (p, keys) in self.held[..6].chunks(3).enumerate() {
            inputs.players[p].axis[1] = axis_from_keys(keys[1], keys[0]);
            if keys[2] {
                inputs.players[p].buttons |= buttons::START;
            }
        }
        for (p, keys) in self.held[6..10].chunks(2).enumerate() {
            inputs.players[p].axis[0] = axis_from_keys(keys[0], keys[1]);
        }
        if self.held[10] {
            inputs.players[0].buttons |= buttons::ACTION;
        }
        inputs
    }
}
