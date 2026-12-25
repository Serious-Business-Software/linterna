//! Rumble and named taps a game asks for (F-160 and the phone input contract). They travel as events of kind
//! [`RUMBLE`] and [`HAPTIC`], so they are output, never state: the windowed runner sends them to the player's pad, and
//! on a phone with no pad for player one to the phone's own haptics. Headless runs and replays ignore them.

use crate::{Event, TickCtx};

/// The event kind a rumble travels as.
pub const RUMBLE: &str = "rumble";

/// The event kind a [`Haptic`] travels as.
pub const HAPTIC: &str = "haptic";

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

/// A tap with a meaning, which each phone plays in its own way. A tick plays at most one, the last it asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Haptic {
    /// A choice moved to the next one, as in a list or a dial.
    Select,
    /// Something small, medium or large hit something.
    Light,
    Medium,
    Heavy,
    /// A hit on something that gives way, or on something hard.
    Soft,
    Rigid,
    /// An action worked, worked with a problem, or failed.
    Success,
    Warning,
    Failure,
}

impl Haptic {
    /// Every haptic, each at the place that is its event's value.
    const ALL: [Haptic; 9] = [
        Haptic::Select,
        Haptic::Light,
        Haptic::Medium,
        Haptic::Heavy,
        Haptic::Soft,
        Haptic::Rigid,
        Haptic::Success,
        Haptic::Warning,
        Haptic::Failure,
    ];

    /// The haptic an event asks for, if it is one.
    pub fn from_event(event: &Event) -> Option<Haptic> {
        let index = usize::try_from(event.value).ok()?;
        (event.kind == HAPTIC).then(|| Haptic::ALL.get(index).copied())?
    }

    /// The one haptic that plays for a tick with these events: the last one asked for.
    pub fn of_tick(events: &[Event]) -> Option<Haptic> {
        events.iter().rev().find_map(Haptic::from_event)
    }

    /// The short rumble that stands for it on a pad, and on a phone that has no tap of its own for it.
    pub const fn rumble(self) -> Rumble {
        match self {
            Haptic::Select => Rumble::new(30, 20),
            Haptic::Light => Rumble::new(40, 25),
            Haptic::Medium => Rumble::new(60, 35),
            Haptic::Heavy => Rumble::new(100, 45),
            Haptic::Soft => Rumble::new(35, 45),
            Haptic::Rigid => Rumble::new(90, 25),
            Haptic::Success => Rumble::new(60, 80),
            Haptic::Warning => Rumble::new(80, 120),
            Haptic::Failure => Rumble::new(100, 180),
        }
    }
}

impl TickCtx {
    /// Asks for `haptic` on the phone, or a short rumble on player one's pad. If a tick asks for several, the last one
    /// plays.
    pub fn haptic(&mut self, haptic: Haptic) {
        self.emit(HAPTIC, 0, haptic as i32);
    }

    /// Asks for `rumble` on `player`'s pad (counting from 0), or the phone's haptics.
    pub fn rumble(&mut self, player: u32, rumble: Rumble) {
        self.emit(RUMBLE, player, rumble.value());
    }
}
