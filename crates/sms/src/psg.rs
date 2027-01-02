//! Deterministic Texas Instruments SN76489 4-channel PSG (`0x7F`) command encoder and event synthesizer.

use alloc::vec::Vec;
use game::Event;

/// Maximum PSG bytes emitted per VBlank frame (`32` bytes easily covers all 4 channels).
pub const MAX_PSG_BYTES_PER_FRAME: usize = 32;

/// Encodes a 10-bit tone divider (`1..=0x3FF`) on tone channel `channel` (`0..=2`) into `[latch, data]` bytes.
pub const fn encode_tone(channel: u8, divider: u16) -> [u8; 2] {
    let ch = (channel & 0x03) << 5;
    let div = divider & 0x03FF;
    let latch = 0x80 | ch | ((div as u8) & 0x0F);
    let data = ((div >> 4) as u8) & 0x3F;
    [latch, data]
}

/// Encodes a 4-bit volume attenuation (`0x0` = loudest, `0xF` = silent) on channel `channel` (`0..=3`).
pub const fn encode_attenuation(channel: u8, attenuation: u8) -> u8 {
    0x90 | ((channel & 0x03) << 5) | (attenuation & 0x0F)
}

/// Encodes SN76489 noise control on channel 3 (`white`: true = white noise, false = periodic; `rate`: `0..=3`).
pub const fn encode_noise(white: bool, rate: u8) -> u8 {
    0xE0 | (if white { 0x04 } else { 0x00 }) | (rate & 0x03)
}

#[derive(Clone, Copy, Debug, Default)]
struct ToneVoice {
    divider: u16,
    sweep: i16,
    atten: u8,
    frames_left: u8,
}

#[derive(Clone, Copy, Debug, Default)]
struct NoiseVoice {
    white: bool,
    rate: u8,
    atten: u8,
    frames_left: u8,
}

/// Deterministic SN76489 4-channel chiptune synthesizer driven by [`TickCtx::emit`] events.
#[derive(Clone, Debug)]
pub struct PsgSynth {
    tones: [ToneVoice; 3],
    noise: NoiseVoice,
    last_atten: [u8; 4],
    last_divider: [u16; 3],
    last_noise_ctrl: u8,
    next_voice: usize,
    initialized: bool,
}

impl Default for PsgSynth {
    fn default() -> PsgSynth {
        Self::new()
    }
}

impl PsgSynth {
    pub const fn new() -> PsgSynth {
        PsgSynth {
            tones: [ToneVoice {
                divider: 0,
                sweep: 0,
                atten: 0x0F,
                frames_left: 0,
            }; 3],
            noise: NoiseVoice {
                white: true,
                rate: 0,
                atten: 0x0F,
                frames_left: 0,
            },
            last_atten: [0x0F; 4],
            last_divider: [0; 3],
            last_noise_ctrl: 0xFF,
            next_voice: 0,
            initialized: false,
        }
    }

    /// Triggers envelopes for `events` and advances all 4 SN76489 channels by one 60 Hz frame, returning port `0x7F` bytes.
    pub fn step(&mut self, events: &[Event]) -> Vec<u8> {
        let mut cmds = Vec::with_capacity(16);
        if !self.initialized {
            self.initialized = true;
            for ch in 0..4u8 {
                cmds.push(encode_attenuation(ch, 0x0F));
            }
        }

        for ev in events {
            self.trigger(ev);
        }

        for ch in 0..3usize {
            let voice = &mut self.tones[ch];
            if voice.frames_left > 0 {
                let div = voice.divider.clamp(0x020, 0x3FE);
                if div != self.last_divider[ch] {
                    self.last_divider[ch] = div;
                    cmds.extend_from_slice(&encode_tone(ch as u8, div));
                }
                let att = voice.atten.min(0x0E);
                if att != self.last_atten[ch] {
                    self.last_atten[ch] = att;
                    cmds.push(encode_attenuation(ch as u8, att));
                }
                let next_div = i32::from(voice.divider) + i32::from(voice.sweep);
                voice.divider = next_div.clamp(0x020, 0x3FE) as u16;
                voice.frames_left -= 1;
                if voice.frames_left < 4 && voice.atten < 0x0E {
                    voice.atten = (voice.atten + 2).min(0x0E);
                }
            } else if self.last_atten[ch] != 0x0F {
                self.last_atten[ch] = 0x0F;
                cmds.push(encode_attenuation(ch as u8, 0x0F));
            }
        }

        if self.noise.frames_left > 0 {
            let ctrl = encode_noise(self.noise.white, self.noise.rate);
            if ctrl != self.last_noise_ctrl {
                self.last_noise_ctrl = ctrl;
                cmds.push(ctrl);
            }
            let att = self.noise.atten.min(0x0E);
            if att != self.last_atten[3] {
                self.last_atten[3] = att;
                cmds.push(encode_attenuation(3, att));
            }
            self.noise.frames_left -= 1;
            if self.noise.frames_left < 4 && self.noise.atten < 0x0E {
                self.noise.atten = (self.noise.atten + 2).min(0x0E);
            }
        } else if self.last_atten[3] != 0x0F {
            self.last_atten[3] = 0x0F;
            cmds.push(encode_attenuation(3, 0x0F));
        }

        if cmds.len() > MAX_PSG_BYTES_PER_FRAME {
            cmds.truncate(MAX_PSG_BYTES_PER_FRAME);
        }
        cmds
    }

    fn trigger(&mut self, event: &Event) {
        let kind = event.kind;
        // Skip internal engine save/service events.
        if kind.starts_with("save.") || kind.starts_with("ask.") || kind.starts_with("launch.") {
            return;
        }
        match kind {
            "explode" | "hit" | "hurt" | "sting" | "crash" => {
                self.noise = NoiseVoice {
                    white: true,
                    rate: 1,
                    atten: 0x01,
                    frames_left: 12,
                };
                self.alloc_tone(0x260, 18, 0x02, 10);
            }
            "coin" | "gem" | "emerald" | "pickup" | "land" | "score" => {
                self.alloc_tone(0x0D4, -10, 0x01, 10);
            }
            "shoot" | "fire" | "laser" | "bolt" => {
                self.alloc_tone(0x090, 16, 0x02, 7);
                self.noise = NoiseVoice {
                    white: true,
                    rate: 0,
                    atten: 0x06,
                    frames_left: 3,
                };
            }
            "dash" | "jump" | "shield" => {
                self.alloc_tone(0x160, -14, 0x02, 9);
            }
            "pause" | "reset" | "click" => {
                self.alloc_tone(0x110, 0, 0x03, 5);
            }
            "end" | "over" => {
                self.alloc_tone(0x1D0, 12, 0x02, 16);
            }
            other => {
                // Deterministic pentatonic mapping via 32-bit FNV-1a hash of event name + value.
                const PENTATONIC: [u16; 8] =
                    [0x1AC, 0x17D, 0x153, 0x11D, 0x0FE, 0x0D6, 0x0BE, 0x0A9];
                let mut h: u32 = 0x811C_9DC5;
                for &b in other.as_bytes() {
                    h ^= u32::from(b);
                    h = h.wrapping_mul(0x0100_0193);
                }
                h ^= event.value as u32;
                let base = PENTATONIC[(h as usize) & 7];
                let sweep = if h & 8 != 0 { -6 } else { 6 };
                self.alloc_tone(base, sweep, 0x02, 8);
            }
        }
    }

    fn alloc_tone(&mut self, divider: u16, sweep: i16, atten: u8, frames: u8) {
        let ch = self
            .tones
            .iter()
            .position(|v| v.frames_left == 0)
            .unwrap_or_else(|| {
                let c = self.next_voice % 3;
                self.next_voice = (self.next_voice + 1) % 3;
                c
            });
        self.tones[ch] = ToneVoice {
            divider,
            sweep,
            atten,
            frames_left: frames,
        };
    }
}
