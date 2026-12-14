//! Online play inputs carried on [`crate::Inputs`].

use crate::MouseInput;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What the engine adds to a tick's inputs in an online match. `None` in every local session, so every existing
/// replay, save and agent input reads and writes unchanged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct NetInputs {
    /// Bit `s` set when slot `s` is taken by a connected player on this tick (rule 14).
    pub present: u8,
    /// The slot whose peer issued this tick's `Inputs::ui` (rule 9); 0 when there is none.
    pub ui_player: u8,
    /// Each slot's pointer, in the game's `mouse_space`, from that slot's peer (rule 9).
    #[serde(skip_serializing_if = "no_pointers")]
    pub pointers: [Option<MouseInput>; 4],
}

fn no_pointers(pointers: &[Option<MouseInput>; 4]) -> bool {
    pointers.iter().all(Option::is_none)
}
