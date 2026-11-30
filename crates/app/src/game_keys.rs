//! Keyboard to game inputs: W/S and Space for player 1, Up/Down and Enter for player 2.

use game::{Inputs, buttons};
use winit::keyboard::KeyCode;

/// The axis for a pair of opposite keys: 0 when both or neither are held, so neither key wins (and a key that is
/// still "held" after the window lost focus cannot bias the move once `GameKeys::clear` has run).
pub fn axis_from_keys(neg: bool, pos: bool) -> i8 {
    i8::from(pos) - i8::from(neg)
}

/// Which game keys are held: up, down and start for each of the two players.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GameKeys {
    held: [bool; 6],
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
            _ => return false,
        };
        self.held[i] = down;
        true
    }

    /// Releases everything, for when the window loses focus and the release events will never arrive.
    pub fn clear(&mut self) {
        self.held = [false; 6];
    }

    pub fn inputs(&self) -> Inputs {
        let mut inputs = Inputs::default();
        for (p, keys) in self.held.chunks(3).enumerate() {
            inputs.players[p].axis[1] = axis_from_keys(keys[1], keys[0]);
            if keys[2] {
                inputs.players[p].buttons |= buttons::START;
            }
        }
        inputs
    }
}
