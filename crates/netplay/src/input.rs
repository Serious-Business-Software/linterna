//! Per-slot input carrier and local-to-slot mapping (rollback netcode rules 9 and 11).

use game::input::canonical_aim;
use game::{Inputs, MouseInput, PlayerInput, UiAction, buttons};
use serde::{Deserialize, Serialize};

/// Lifecycle button bits (14 and 15) that are never sent over the network (rule 9).
const LIFECYCLE_MASK: u16 = buttons::BACKGROUNDED | buttons::RESUMED;

/// One slot's input for one tick, as a peer produces it and the wire carries it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SlotInput {
    /// Clamped player input; lifecycle bits 14 and 15 are always clear (rule 9).
    pub player: PlayerInput,
    /// Canonical aim, as [`Inputs::clamped`] produces it.
    pub aim: Option<[i16; 2]>,
    /// Clamped pointer for this slot.
    pub pointer: Option<MouseInput>,
    /// Optional UI action candidate for this tick.
    pub ui: Option<UiAction>,
}

impl SlotInput {
    /// Canonicalizes axes, aim and pointer, and clears lifecycle bits 14 and 15 (rule 9).
    pub fn clamped(self) -> SlotInput {
        let mut player = self.player.clamped();
        player.buttons &= !LIFECYCLE_MASK;
        SlotInput {
            player,
            aim: canonical_aim(self.aim),
            pointer: self.pointer.map(MouseInput::clamped),
            ui: self.ui,
        }
    }
}

/// Maps a local resolver's [`Inputs`] onto the slots in `owned_mask` (rule 11).
///
/// Local player `i` maps to the `i`-th owned slot in ascending slot order. The local `mouse` and `ui` belong to
/// the lowest owned slot. Inputs are clamped and lifecycle bits 14 and 15 are cleared from every slot's buttons.
pub fn local_slots(inputs: &Inputs, owned_mask: u8) -> [Option<SlotInput>; 4] {
    let clamped = inputs.clamped();
    let owned = owned_mask & 0b1111;
    let mut out = [None; 4];
    let mut local_index = 0usize;
    for (slot, entry) in out.iter_mut().enumerate() {
        if (owned & (1 << slot)) == 0 {
            continue;
        }
        let mut player = clamped.players[local_index];
        player.buttons &= !LIFECYCLE_MASK;
        let (pointer, ui) = if local_index == 0 {
            (clamped.mouse, clamped.ui)
        } else {
            (None, None)
        };
        *entry = Some(SlotInput {
            player,
            aim: clamped.aim[local_index],
            pointer,
            ui,
        });
        local_index += 1;
    }
    out
}
