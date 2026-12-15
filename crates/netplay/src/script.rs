//! Deterministic seeded input generator for sync tests and match fingerprints (rules 8, 18).

use crate::SlotInput;
use fixed::{Fx, WorldPos};
use game::{MouseInput, PlayerInput, buttons};

/// Lifecycle button bits that never appear in online slot inputs (rule 9).
const LIFECYCLE_MASK: u16 = buttons::BACKGROUNDED | buttons::RESUMED;

/// A deterministic, seeded xorshift64 generator of [`SlotInput`]s (no OS randomness, integer only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputScript {
    seed: u64,
}

impl InputScript {
    /// Creates an input script from `seed`.
    pub const fn new(seed: u64) -> InputScript {
        InputScript { seed }
    }

    /// The seed this script was created with.
    pub const fn seed(&self) -> u64 {
        self.seed
    }

    /// Deterministic [`SlotInput`] for `(tick, slot)`.
    pub fn at(&self, tick: u32, slot: usize) -> SlotInput {
        // Hold movement axes in short 4-tick windows so games traverse space while buttons and aim still vary.
        let move_word = mix_word(self.seed, tick / 4, slot as u32, 1);
        let tick_word = mix_word(self.seed, tick, slot as u32, 2);
        let extra_word = mix_word(self.seed, tick, slot as u32, 3);

        let axis = [axis_from(move_word), axis_from(move_word >> 8)];
        let buttons = if (tick_word & 0b11) == 0 {
            ((tick_word >> 4) as u16) & !LIFECYCLE_MASK
        } else {
            0
        };
        let aim = if (tick_word & 0b1100) == 0 {
            let ax = ((extra_word & 0xFFFF) as i16).max(-32767);
            let ay = (((extra_word >> 16) & 0xFFFF) as i16).max(-32767);
            (ax != 0 || ay != 0).then_some([ax, ay])
        } else {
            None
        };
        let pointer = if (tick_word & 0b11_0000) == 0 {
            let px = (((extra_word >> 32) & 0xFF) as i32) - 128;
            let py = (((extra_word >> 40) & 0xFF) as i32) - 128;
            let btns = ((extra_word >> 48) & 0x07) as u8;
            let wheel = ((((extra_word >> 52) & 0x07) as i16) - 3).clamp(-2, 2);
            Some(
                MouseInput {
                    pos: WorldPos::from_units(Fx::from_int(px), Fx::from_int(py)),
                    buttons: btns,
                    wheel,
                }
                .clamped(),
            )
        } else {
            None
        };

        SlotInput {
            player: PlayerInput { axis, buttons },
            aim,
            pointer,
            ui: None,
        }
        .clamped()
    }

    /// Deterministic four-slot input array for `tick`.
    pub fn slots_at(&self, tick: u32) -> [SlotInput; 4] {
        std::array::from_fn(|slot| self.at(tick, slot))
    }
}

fn axis_from(word: u64) -> i8 {
    match (word & 0b11) as u8 {
        1 => -1,
        2 => 1,
        _ => 0,
    }
}

fn xorshift64(mut x: u64) -> u64 {
    if x == 0 {
        x = 0x9E37_79B9_7F4A_7C15;
    }
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    x
}

fn mix_word(seed: u64, tick: u32, slot: u32, stream: u32) -> u64 {
    let mut x = seed ^ 0x9E37_79B9_7F4A_7C15;
    x = xorshift64(x ^ u64::from(tick).wrapping_mul(0xBF58_476D_1CE4_E5B9));
    x = xorshift64(x ^ (u64::from(slot) << 32) ^ u64::from(stream));
    xorshift64(x)
}
