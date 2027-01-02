//! Two-channel Atari 2600 TIA polynomial audio synthesis triggered by [`TickCtx::emit`](game::TickCtx::emit)
//! game events, with automatic pitch slides and linear frame-decay envelopes.

use crate::tia::TiaChannel;
use alloc::vec::Vec;
use game::Event;

/// Envelope and TIA distortion parameters for one synthesized sound effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TiaPatch {
    /// 4-bit TIA polynomial distortion (`0..=15`: `4` pure square, `8` white noise, `12` div-3 tone, `6` bass).
    pub audc: u8,
    /// Starting 5-bit frequency divider (`0..=31`).
    pub audf_start: u8,
    /// Signed divider step added after each 60 Hz NTSC frame.
    pub audf_step: i8,
    /// Peak 4-bit volume (`1..=15`).
    pub audv_start: u8,
    /// Duration in 60 Hz NTSC frames (`1..=255`).
    pub frames: u8,
    /// Voice-stealing priority when both TIA audio channels are busy.
    pub priority: u8,
}

#[derive(Clone, Copy, Debug, Default)]
struct ActiveVoice {
    patch: Option<TiaPatch>,
    elapsed: u8,
}

impl ActiveVoice {
    fn current(&self) -> TiaChannel {
        let Some(p) = self.patch else {
            return TiaChannel::default();
        };
        let total = u32::from(p.frames.max(1));
        let done = u32::from(self.elapsed);
        if done >= total {
            return TiaChannel::default();
        }
        let left = total - done;
        let audv = (u32::from(p.audv_start.min(15)) * left)
            .div_ceil(total)
            .clamp(1, 15) as u8;
        let freq = i32::from(p.audf_start) + i32::from(p.audf_step) * (done as i32);
        TiaChannel {
            audc: p.audc & 0x0F,
            audf: freq.clamp(0, 31) as u8,
            audv,
        }
    }

    fn advance(&mut self) {
        if let Some(p) = self.patch {
            self.elapsed = self.elapsed.saturating_add(1);
            if self.elapsed >= p.frames.max(1) {
                self.patch = None;
                self.elapsed = 0;
            }
        }
    }

    fn score(&self) -> u16 {
        match self.patch {
            None => 0,
            Some(p) => (u16::from(p.priority) << 8) | u16::from(self.current().audv),
        }
    }
}

/// Two-channel TIA sound synthesizer driven by gameplay events.
#[derive(Clone, Debug, Default)]
pub struct TiaSynth {
    patches: Vec<(&'static str, TiaPatch)>,
    voices: [ActiveVoice; 2],
}

impl TiaSynth {
    pub fn new() -> TiaSynth {
        TiaSynth::default()
    }

    /// Registers or overrides a named event patch.
    pub fn with_patch(mut self, event: &'static str, patch: TiaPatch) -> TiaSynth {
        if let Some(slot) = self.patches.iter_mut().find(|(k, _)| *k == event) {
            slot.1 = patch;
        } else {
            self.patches.push((event, patch));
        }
        self
    }

    /// Advances existing envelopes by one 60 Hz frame, triggers any newly emitted events, and
    /// returns the `[AUD0, AUD1]` register states for this frame.
    pub fn step(&mut self, events: &[Event]) -> [TiaChannel; 2] {
        self.voices[0].advance();
        self.voices[1].advance();

        for event in events {
            if is_system_event(event.kind) {
                continue;
            }
            let patch = self
                .patches
                .iter()
                .find(|(k, _)| *k == event.kind)
                .map(|(_, p)| *p)
                .unwrap_or_else(|| builtin_patch(event.kind));
            self.trigger(patch);
        }

        [self.voices[0].current(), self.voices[1].current()]
    }

    fn trigger(&mut self, patch: TiaPatch) {
        let idx = if self.voices[0].patch.is_none() {
            0
        } else if self.voices[1].patch.is_none() {
            1
        } else if self.voices[0].score() <= self.voices[1].score() {
            0
        } else {
            1
        };
        self.voices[idx] = ActiveVoice {
            patch: Some(patch),
            elapsed: 0,
        };
    }
}

fn is_system_event(kind: &str) -> bool {
    kind.starts_with(game::signal::ASK)
        || kind.starts_with("save.")
        || kind.starts_with("launch.")
        || kind.starts_with("video.")
        || kind.starts_with("haptic.")
        || kind.starts_with("progress.")
        || [
            game::save::SAVE,
            game::save::LOAD,
            game::save::DELETE,
            game::haptics::HAPTIC,
            game::haptics::RUMBLE,
            game::progress::UNLOCK,
            game::progress::PROGRESS,
            game::progress::ADD_PROGRESS,
            game::progress::SCORE,
        ]
        .contains(&kind)
}

fn builtin_patch(kind: &str) -> TiaPatch {
    if contains_any(
        kind,
        &["boom", "explod", "crash", "sting", "over", "dead", "end"],
    ) {
        TiaPatch {
            audc: 8,
            audf_start: 10,
            audf_step: 2,
            audv_start: 15,
            frames: 12,
            priority: 8,
        }
    } else if contains_any(
        kind,
        &["coin", "pickup", "vault", "core", "score", "land", "point"],
    ) {
        TiaPatch {
            audc: 12,
            audf_start: 13,
            audf_step: -1,
            audv_start: 14,
            frames: 7,
            priority: 7,
        }
    } else if contains_any(kind, &["fire", "shoot", "laser", "shot", "zap"]) {
        TiaPatch {
            audc: 4,
            audf_start: 5,
            audf_step: 2,
            audv_start: 12,
            frames: 6,
            priority: 5,
        }
    } else if contains_any(
        kind,
        &["hit", "bounce", "hurt", "wall", "paddle", "bite", "click"],
    ) {
        TiaPatch {
            audc: 4,
            audf_start: 16,
            audf_step: 1,
            audv_start: 13,
            frames: 4,
            priority: 6,
        }
    } else {
        // Deterministic FNV-1a pitched blip for any custom gameplay event.
        let mut h: u32 = 0x811c_9dc5;
        for &b in kind.as_bytes() {
            h ^= u32::from(b);
            h = h.wrapping_mul(0x0100_0193);
        }
        TiaPatch {
            audc: 12,
            audf_start: (6 + (h % 18)) as u8,
            audf_step: 0,
            audv_start: 11,
            frames: 5,
            priority: 4,
        }
    }
}

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    let bytes = haystack.as_bytes();
    for needle in needles {
        let nb = needle.as_bytes();
        if nb.len() <= bytes.len() {
            for start in 0..=(bytes.len() - nb.len()) {
                if bytes[start..start + nb.len()]
                    .iter()
                    .zip(nb)
                    .all(|(a, b)| a.to_ascii_lowercase() == *b)
                {
                    return true;
                }
            }
        }
    }
    false
}
