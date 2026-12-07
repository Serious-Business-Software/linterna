//! Rumble a game asks for (F-160). It travels as an event of kind [`RUMBLE`], so it is output, never state: the
//! windowed runner sends it to the player's pad, and on a phone with no pad for player one to the phone's own
//! haptics. Headless runs and replays ignore it.

use crate::{Event, TickCtx};

/// The event kind a rumble travels as.
pub const RUMBLE: &str = "rumble";

/// How hard (a percentage) and how long to rumble.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rumble {
    strength: u8,
    duration_ms: u16,
}

impl Rumble {
    /// A rumble at `strength` percent (more counts as 100) for `duration_ms` milliseconds.
    pub const fn new(strength: u8, duration_ms: u16) -> Rumble {
        Rumble {
            strength: if strength > 100 { 100 } else { strength },
            duration_ms,
        }
    }

    pub const fn strength(&self) -> u8 {
        self.strength
    }

    pub const fn duration_ms(&self) -> u16 {
        self.duration_ms
    }

    /// The player and rumble an event asks for, if it is a rumble.
    pub fn from_event(event: &Event) -> Option<(u32, Rumble)> {
        if event.kind != RUMBLE {
            return None;
        }
        let value = event.value as u32;
        let strength = u8::try_from(value >> 16).ok()?;
        Some((event.id, Rumble::new(strength, (value & 0xffff) as u16)))
    }

    fn value(&self) -> i32 {
        (i32::from(self.strength) << 16) | i32::from(self.duration_ms)
    }
}

impl TickCtx {
    /// Asks for `rumble` on `player`'s pad (counting from 0), or the phone's haptics.
    pub fn rumble(&mut self, player: u32, rumble: Rumble) {
        self.emit(RUMBLE, player, rumble.value());
    }
}
