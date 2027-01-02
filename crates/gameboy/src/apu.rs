//! Deterministic synthesis of [`game::Event`] triggers into Game Boy 4-channel APU registers.

use game::Event;
use game::save::{DELETE, LOAD, SAVE};

pub const TRIGGER_PULSE1: u8 = 0x01;
pub const TRIGGER_PULSE2: u8 = 0x02;
pub const TRIGGER_WAVE: u8 = 0x04;
pub const TRIGGER_NOISE: u8 = 0x08;

/// Hardware register snapshot for the four Game Boy sound channels (`NR10..NR44`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ApuState {
    /// Bitmask of channels triggered during this frame (`TRIGGER_*`).
    pub triggered: u8,
    pub nr10: u8,
    pub nr11: u8,
    pub nr12: u8,
    pub nr13: u8,
    pub nr14: u8,
    pub nr21: u8,
    pub nr22: u8,
    pub nr23: u8,
    pub nr24: u8,
    pub nr30: u8,
    pub nr31: u8,
    pub nr32: u8,
    pub nr33: u8,
    pub nr34: u8,
    pub nr41: u8,
    pub nr42: u8,
    pub nr43: u8,
    pub nr44: u8,
}

impl ApuState {
    pub const WIRE_BYTES: usize = 20;

    /// Synthesizes APU register writes for all gameplay events emitted during the current frame.
    pub fn from_events(events: &[Event]) -> ApuState {
        let mut apu = ApuState::default();
        for ev in events {
            if is_internal_system_event(ev.kind) {
                continue;
            }
            if is_reward_event(ev.kind) {
                // Bright upward sweep on Pulse 1 (classic Game Boy coin/pickup chime).
                let step = (ev.value.unsigned_abs() % 8) as u16;
                let freq = (1720 + step * 16).min(2016);
                apu.triggered |= TRIGGER_PULSE1;
                apu.nr10 = 0x15; // sweep time 1, upward, shift 5
                apu.nr11 = 0x88; // 50% duty, short length
                apu.nr12 = 0xF2; // max initial volume, decay
                apu.nr13 = (freq & 0xFF) as u8;
                apu.nr14 = 0x80 | (((freq >> 8) & 0x07) as u8);
            } else if is_hazard_event(ev.kind) || ev.value < 0 {
                // Crisp LFSR noise burst on Channel 4.
                let poly = ((ev.id & 0x03) as u8) | 0x34;
                apu.triggered |= TRIGGER_NOISE;
                apu.nr41 = 0x18;
                apu.nr42 = 0xF2;
                apu.nr43 = poly;
                apu.nr44 = 0xC0;
            } else if is_fanfare_event(ev.kind) {
                // Melodic wave channel tone on Channel 3.
                let freq: u16 = 1540;
                apu.triggered |= TRIGGER_WAVE;
                apu.nr30 = 0x80;
                apu.nr31 = 0x40;
                apu.nr32 = 0x20; // 100% output level
                apu.nr33 = (freq & 0xFF) as u8;
                apu.nr34 = 0x80 | (((freq >> 8) & 0x07) as u8);
            } else {
                // Action/bounce/jump square blip on Pulse 2.
                let offset = ((ev.id.wrapping_add(ev.value.unsigned_abs())) % 12) as u16;
                let freq = (1420 + offset * 28).min(1980);
                apu.triggered |= TRIGGER_PULSE2;
                apu.nr21 = 0x84; // 50% duty
                apu.nr22 = 0xD1; // crisp decay
                apu.nr23 = (freq & 0xFF) as u8;
                apu.nr24 = 0x80 | (((freq >> 8) & 0x07) as u8);
            }
        }
        apu
    }

    pub const fn pulse1_triggered(&self) -> bool {
        (self.triggered & TRIGGER_PULSE1) != 0
    }

    pub const fn pulse2_triggered(&self) -> bool {
        (self.triggered & TRIGGER_PULSE2) != 0
    }

    pub const fn wave_triggered(&self) -> bool {
        (self.triggered & TRIGGER_WAVE) != 0
    }

    pub const fn noise_triggered(&self) -> bool {
        (self.triggered & TRIGGER_NOISE) != 0
    }

    pub fn to_bytes(self) -> [u8; Self::WIRE_BYTES] {
        [
            self.triggered,
            self.nr10,
            self.nr11,
            self.nr12,
            self.nr13,
            self.nr14,
            self.nr21,
            self.nr22,
            self.nr23,
            self.nr24,
            self.nr30,
            self.nr31,
            self.nr32,
            self.nr33,
            self.nr34,
            self.nr41,
            self.nr42,
            self.nr43,
            self.nr44,
            0,
        ]
    }

    pub fn from_bytes(b: &[u8]) -> Option<ApuState> {
        if b.len() < Self::WIRE_BYTES {
            return None;
        }
        Some(ApuState {
            triggered: b[0],
            nr10: b[1],
            nr11: b[2],
            nr12: b[3],
            nr13: b[4],
            nr14: b[5],
            nr21: b[6],
            nr22: b[7],
            nr23: b[8],
            nr24: b[9],
            nr30: b[10],
            nr31: b[11],
            nr32: b[12],
            nr33: b[13],
            nr34: b[14],
            nr41: b[15],
            nr42: b[16],
            nr43: b[17],
            nr44: b[18],
        })
    }
}

fn contains_ignore_ascii_case(haystack: &str, needle: &str) -> bool {
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    if n.is_empty() || n.len() > h.len() {
        return false;
    }
    h.windows(n.len()).any(|w| w.eq_ignore_ascii_case(n))
}

fn is_internal_system_event(kind: &str) -> bool {
    kind.starts_with("linterna.") || [SAVE, LOAD, DELETE].contains(&kind)
}

fn is_reward_event(kind: &str) -> bool {
    [
        "coin", "score", "pickup", "gem", "star", "catch", "point", "bonus",
    ]
    .iter()
    .any(|k| contains_ignore_ascii_case(kind, k))
}

fn is_hazard_event(kind: &str) -> bool {
    [
        "hit", "hurt", "damage", "explode", "sting", "hazard", "die", "miss", "crash",
    ]
    .iter()
    .any(|k| contains_ignore_ascii_case(kind, k))
}

fn is_fanfare_event(kind: &str) -> bool {
    ["win", "clear", "level", "start", "round"]
        .iter()
        .any(|k| contains_ignore_ascii_case(kind, k))
}
