//! 3-channel AY-3-8914 PSG sound synthesizer driven by deterministic Linterna [`game::Event`] triggers.

use crate::stic::PsgState;
use alloc::vec::Vec;
use game::Event;

/// Authored or preset AY-3-8914 sound envelope triggered by a matching [`Event::kind`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SoundCue {
    pub kind: &'static str,
    /// Starting 12-bit tone period (`1..=0x0FFF`; smaller = higher pitch on the 3.579545 MHz / 16 clock).
    pub period: u16,
    /// Signed change applied to `period` on each 60 Hz NTSC frame (arpeggios / laser sweeps).
    pub period_delta: i16,
    /// Starting 4-bit amplitude (`1..=15`).
    pub volume: u8,
    /// Total 60 Hz frames before the voice decays to 0.
    pub frames: u8,
    /// Whether square-wave tone output is enabled on the assigned channel.
    pub tone: bool,
    /// Optional 5-bit white-noise period (`0..=31`) mixed into the assigned channel.
    pub noise_period: Option<u8>,
}

#[derive(Clone, Copy, Debug, Default)]
struct ActiveVoice {
    period: i32,
    period_delta: i32,
    initial_volume: u8,
    total_frames: u8,
    frames_left: u8,
    tone: bool,
    noise_period: Option<u8>,
    age: u32,
}

/// Built-in retro Intellivision PSG sound cues for common arcade events.
const BUILTIN_CUES: [SoundCue; 15] = [
    SoundCue {
        kind: "pickup",
        period: 0x00A8,
        period_delta: -6,
        volume: 14,
        frames: 12,
        tone: true,
        noise_period: None,
    },
    SoundCue {
        kind: "coin",
        period: 0x0096,
        period_delta: -5,
        volume: 14,
        frames: 14,
        tone: true,
        noise_period: None,
    },
    SoundCue {
        kind: "score",
        period: 0x00B4,
        period_delta: -6,
        volume: 13,
        frames: 12,
        tone: true,
        noise_period: None,
    },
    SoundCue {
        kind: "land",
        period: 0x00C8,
        period_delta: -8,
        volume: 14,
        frames: 15,
        tone: true,
        noise_period: None,
    },
    SoundCue {
        kind: "fire",
        period: 0x0070,
        period_delta: 14,
        volume: 13,
        frames: 10,
        tone: true,
        noise_period: None,
    },
    SoundCue {
        kind: "shoot",
        period: 0x0078,
        period_delta: 14,
        volume: 13,
        frames: 10,
        tone: true,
        noise_period: None,
    },
    SoundCue {
        kind: "pulse",
        period: 0x0068,
        period_delta: 12,
        volume: 13,
        frames: 9,
        tone: true,
        noise_period: None,
    },
    SoundCue {
        kind: "blast",
        period: 0x0220,
        period_delta: 18,
        volume: 15,
        frames: 16,
        tone: true,
        noise_period: Some(14),
    },
    SoundCue {
        kind: "hit",
        period: 0x02A0,
        period_delta: 20,
        volume: 15,
        frames: 18,
        tone: true,
        noise_period: Some(18),
    },
    SoundCue {
        kind: "sting",
        period: 0x0260,
        period_delta: 16,
        volume: 14,
        frames: 16,
        tone: true,
        noise_period: Some(12),
    },
    SoundCue {
        kind: "click",
        period: 0x0050,
        period_delta: 4,
        volume: 10,
        frames: 3,
        tone: true,
        noise_period: None,
    },
    SoundCue {
        kind: "step",
        period: 0x00E0,
        period_delta: 6,
        volume: 9,
        frames: 4,
        tone: true,
        noise_period: None,
    },
    SoundCue {
        kind: "start",
        period: 0x0110,
        period_delta: -6,
        volume: 14,
        frames: 18,
        tone: true,
        noise_period: None,
    },
    SoundCue {
        kind: "over",
        period: 0x01C0,
        period_delta: 10,
        volume: 14,
        frames: 24,
        tone: true,
        noise_period: None,
    },
    SoundCue {
        kind: "end",
        period: 0x01A0,
        period_delta: 8,
        volume: 14,
        frames: 22,
        tone: true,
        noise_period: None,
    },
];

/// Synthesizes 3-channel AY-3-8914 PSG register frames from game events.
#[derive(Clone, Debug, Default)]
pub struct SoundSynth {
    cues: Vec<SoundCue>,
    voices: [ActiveVoice; 3],
    counter: u32,
}

impl SoundSynth {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers custom sound cues that override built-in presets of the same `kind`.
    pub fn with_cues(mut self, cues: &[SoundCue]) -> Self {
        self.cues.extend_from_slice(cues);
        self
    }

    /// Triggers an AY-3-8914 voice from a game [`Event`]. Internal engine `save.*` / `ask.*` events stay silent.
    pub fn trigger(&mut self, event: Event) {
        if event.kind.is_empty()
            || event.kind.starts_with("save.")
            || event.kind.starts_with("ask.")
            || event.kind.starts_with("launch.")
            || event.kind.starts_with("progress.")
        {
            return;
        }
        let cue = self
            .cues
            .iter()
            .rev()
            .find(|c| c.kind == event.kind)
            .copied()
            .or_else(|| BUILTIN_CUES.iter().find(|c| c.kind == event.kind).copied())
            .unwrap_or_else(|| fallback_cue(event));

        let slot = self.choose_channel();
        self.counter = self.counter.wrapping_add(1);
        let frames = cue.frames.max(1);
        self.voices[slot] = ActiveVoice {
            period: i32::from(cue.period.clamp(16, 0x0FFF)),
            period_delta: i32::from(cue.period_delta),
            initial_volume: cue.volume.clamp(1, 15),
            total_frames: frames,
            frames_left: frames,
            tone: cue.tone,
            noise_period: cue.noise_period,
            age: self.counter,
        };
    }

    /// Advances all 3 channel envelopes by one 60 Hz frame and returns the updated [`PsgState`].
    pub fn step_frame(&mut self) -> PsgState {
        let mut psg = PsgState::default();
        let mut shared_noise: Option<u8> = None;

        for (ch, voice) in self.voices.iter_mut().enumerate() {
            if voice.frames_left == 0 {
                psg.mute_channel(ch);
                continue;
            }
            let total = u32::from(voice.total_frames.max(1));
            let left = u32::from(voice.frames_left);
            let vol = ((u32::from(voice.initial_volume) * left).div_ceil(total)).clamp(1, 15) as u8;
            let period = voice.period.clamp(16, 0x0FFF) as u16;

            let mut mixer_clear = 0u8;
            if voice.tone {
                psg.regs[ch] = (period & 0xFF) as u8;
                psg.regs[4 + ch] = ((period >> 8) & 0x0F) as u8;
                mixer_clear |= 1u8 << ch;
            }
            if let Some(np) = voice.noise_period {
                shared_noise = Some(np & 0x1F);
                mixer_clear |= 1u8 << (ch + 3);
            }
            if mixer_clear != 0 {
                psg.regs[8] &= !mixer_clear;
                psg.regs[11 + ch] = vol;
            }

            voice.period = (voice.period + voice.period_delta).clamp(16, 0x0FFF);
            voice.frames_left -= 1;
        }

        if let Some(np) = shared_noise {
            psg.regs[9] = np;
        }
        psg
    }

    fn choose_channel(&self) -> usize {
        for (i, v) in self.voices.iter().enumerate() {
            if v.frames_left == 0 {
                return i;
            }
        }
        let mut best = 0;
        for i in 1..3 {
            let a = &self.voices[i];
            let b = &self.voices[best];
            if (a.frames_left, a.age) < (b.frames_left, b.age) {
                best = i;
            }
        }
        best
    }
}

fn fallback_cue(event: Event) -> SoundCue {
    // Deterministic FNV-1a pitch hash so any custom game event produces a crisp musical tone.
    let mut h: u32 = 0x811C_9DC5;
    for &b in event.kind.as_bytes() {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x0100_0193);
    }
    h ^= event.id.wrapping_mul(37) ^ (event.value as u32);
    let period = 0x0080 + ((h & 0x01FF) as u16);
    SoundCue {
        kind: event.kind,
        period,
        period_delta: -2,
        volume: 12,
        frames: 10,
        tone: true,
        noise_period: None,
    }
}
