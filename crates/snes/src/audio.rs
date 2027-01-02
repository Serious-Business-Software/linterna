//! SPC700 / S-DSP BRR synthesizer commands transmitted over SNES APU I/O ports `$2140..$2143`.

use alloc::vec::Vec;
use game::Event;
use game::save::{DELETE, LOAD, SAVE};

/// Built-in BRR instrument waveforms uploaded into SPC700 Audio RAM at boot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum SpcWave {
    #[default]
    Square = 0,
    Triangle = 1,
    Saw = 2,
    Noise = 3,
}

impl SpcWave {
    pub const fn from_bits(bits: u8) -> SpcWave {
        match bits & 0x03 {
            0 => SpcWave::Square,
            1 => SpcWave::Triangle,
            2 => SpcWave::Saw,
            _ => SpcWave::Noise,
        }
    }
}

/// Named sound effect patch mapped to a [`Game`](game::Game) event kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpcPatch {
    pub wave: SpcWave,
    /// Encoded pitch step (`1..=255`; shifted by `<< 5` in SPC700 to 14-bit S-DSP `VxPITCH`).
    pub pitch: u8,
    /// S-DSP 7-bit channel volume (`1..=127`).
    pub volume: u8,
    /// Preferred S-DSP voice (`0..=7`), or `0xFF` for automatic round-robin voice allocation.
    pub voice: u8,
}

/// One 4-byte command packet delivered to the SPC700 sound driver over `$2140..$2143`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SpcCommand {
    /// Non-zero rolling sequence counter written to `$2140` (`APUIO0`) last to trigger execution.
    pub seq: u8,
    /// Target S-DSP hardware voice (`0..=7`).
    pub voice: u8,
    /// BRR waveform source index (`0..=3`).
    pub wave: SpcWave,
    /// Pitch step written to `$2142` (`APUIO2`).
    pub pitch: u8,
    /// 7-bit channel volume (`0..=127`) written to `$2143` (`APUIO3`).
    pub volume: u8,
}

impl SpcCommand {
    /// Packs the command into `[APUIO0 ($2140), APUIO1 ($2141), APUIO2 ($2142), APUIO3 ($2143)]`.
    pub const fn to_ports(self) -> [u8; 4] {
        [
            self.seq,
            0x80 | ((self.wave as u8 & 0x03) << 4) | (self.voice & 0x07),
            self.pitch,
            self.volume & 0x7F,
        ]
    }

    /// Unpacks a 4-byte port packet if bit 7 of `APUIO1` marks a key-on command and `seq != 0`.
    pub const fn from_ports(ports: [u8; 4]) -> Option<SpcCommand> {
        if ports[0] == 0 || (ports[1] & 0x80) == 0 {
            return None;
        }
        Some(SpcCommand {
            seq: ports[0],
            voice: ports[1] & 0x07,
            wave: SpcWave::from_bits(ports[1] >> 4),
            pitch: ports[2],
            volume: ports[3] & 0x7F,
        })
    }
}

/// Maps [`TickCtx::emit`](game::TickCtx::emit) game events to SPC700 / S-DSP commands.
#[derive(Clone, Debug)]
pub struct SoundTable {
    patches: Vec<(&'static str, SpcPatch)>,
    next_seq: u8,
    next_voice: u8,
}

impl Default for SoundTable {
    fn default() -> Self {
        Self::new()
    }
}

impl SoundTable {
    pub fn new() -> SoundTable {
        SoundTable {
            patches: Vec::new(),
            next_seq: 1,
            next_voice: 0,
        }
    }

    /// Registers an explicit BRR synth patch for `event_kind`.
    pub fn with_patch(mut self, event_kind: &'static str, patch: SpcPatch) -> SoundTable {
        if let Some(slot) = self.patches.iter_mut().find(|(k, _)| *k == event_kind) {
            slot.1 = patch;
        } else {
            self.patches.push((event_kind, patch));
        }
        self
    }

    /// Synthesizes an [`SpcCommand`] for `event`, returning `None` for non-audio host events (`save`, `load`, etc.).
    pub fn synthesize(&mut self, event: Event) -> Option<SpcCommand> {
        let kind = event.kind;
        if [SAVE, LOAD, DELETE].contains(&kind)
            || kind.starts_with(game::signal::ASK)
            || kind.starts_with("launch.")
            || [
                game::haptics::HAPTIC,
                game::haptics::RUMBLE,
                game::progress::UNLOCK,
                game::progress::PROGRESS,
                game::progress::ADD_PROGRESS,
                game::progress::SCORE,
            ]
            .contains(&kind)
        {
            return None;
        }

        let seq = self.bump_seq();
        if let Some(patch) = self
            .patches
            .iter()
            .find(|(k, _)| *k == kind)
            .map(|(_, p)| *p)
        {
            let voice = if patch.voice < 8 {
                patch.voice
            } else {
                self.bump_voice()
            };
            return Some(SpcCommand {
                seq,
                voice,
                wave: patch.wave,
                pitch: patch.pitch.max(8),
                volume: patch.volume.clamp(1, 127),
            });
        }

        // Deterministic arcade pentatonic synthesizer fallback from event kind & id.
        let mut h: u32 = 0x811C_9DC5;
        for &b in kind.as_bytes() {
            h ^= u32::from(b);
            h = h.wrapping_mul(0x0100_0193);
        }
        h ^= event.id.wrapping_mul(0x9E37_79B9);
        const PENTATONIC_STEPS: [u8; 8] = [32, 36, 40, 48, 54, 64, 72, 96];
        let lower_hit = kind.contains("boom")
            || kind.contains("explode")
            || kind.contains("hit")
            || kind.contains("sting");
        let wave = if lower_hit {
            SpcWave::Noise
        } else {
            SpcWave::from_bits((h >> 8) as u8 % 3)
        };
        let pitch = PENTATONIC_STEPS[(h as usize) & 7];
        let voice = self.bump_voice();
        Some(SpcCommand {
            seq,
            voice,
            wave,
            pitch,
            volume: 104,
        })
    }

    fn bump_seq(&mut self) -> u8 {
        let s = if self.next_seq == 0 { 1 } else { self.next_seq };
        self.next_seq = s.wrapping_add(1);
        if self.next_seq == 0 {
            self.next_seq = 1;
        }
        s
    }

    fn bump_voice(&mut self) -> u8 {
        let v = self.next_voice & 0x03;
        self.next_voice = (v + 1) & 0x03;
        v
    }
}
