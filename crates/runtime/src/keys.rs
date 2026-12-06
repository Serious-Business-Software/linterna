//! Which movement keys are held.

use winit::keyboard::KeyCode;

/// The move vector for held keys, in the order up, down, left, right. Opposite keys cancel.
pub fn held_input(keys: [bool; 4]) -> [i8; 2] {
    let k = keys.map(i8::from);
    [k[3] - k[2], k[0] - k[1]]
}

/// Held state of the four movement keys (WASD and the arrows), in the order up, down, left, right.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Keys {
    held: [bool; 4],
}

impl Keys {
    /// Records a press or release. Returns false when `code` is not a movement key.
    pub fn press(&mut self, code: KeyCode, down: bool) -> bool {
        let i = match code {
            KeyCode::KeyW | KeyCode::ArrowUp => 0,
            KeyCode::KeyS | KeyCode::ArrowDown => 1,
            KeyCode::KeyA | KeyCode::ArrowLeft => 2,
            KeyCode::KeyD | KeyCode::ArrowRight => 3,
            _ => return false,
        };
        self.held[i] = down;
        true
    }

    /// Releases everything, for when the window loses focus and the release events will never arrive.
    pub fn clear(&mut self) {
        self.held = [false; 4];
    }

    /// The player's move while any movement key is held (even when opposite keys cancel to zero, which means standing
    /// still), or `None` when nothing is held and the script applies.
    pub fn override_input(&self) -> Option<[i8; 2]> {
        self.held.contains(&true).then(|| held_input(self.held))
    }
}
