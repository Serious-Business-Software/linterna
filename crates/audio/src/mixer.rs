//! Pure-Rust stereo bus mixer with linear resampling, mono equal-power panning, and stereo balance.

use crate::sound::{SoundData, clamp_finite};
use serde::{Deserialize, Serialize};
use std::{f32::consts::FRAC_PI_4, sync::Arc};

/// Maximum number of concurrent one-shot voices kept in the mixer.
pub const MAX_VOICES: usize = 64;
fn clamp_unit(v: f32) -> f32 {
    clamp_finite(v, 0.0, 1.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Bus {
    Master,
    Music,
    Sfx,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BusVolumes {
    pub master: f32,
    pub music: f32,
    pub sfx: f32,
}

impl Default for BusVolumes {
    fn default() -> BusVolumes {
        Self {
            master: 1.0,
            music: 1.0,
            sfx: 1.0,
        }
    }
}

impl BusVolumes {
    pub fn set(&mut self, bus: Bus, volume: f32) {
        let v = clamp_unit(volume);
        match bus {
            Bus::Master => self.master = v,
            Bus::Music => self.music = v,
            Bus::Sfx => self.sfx = v,
        }
    }
    pub fn get(&self, bus: Bus) -> f32 {
        match bus {
            Bus::Master => self.master,
            Bus::Music => self.music,
            Bus::Sfx => self.sfx,
        }
    }
    pub fn effective(&self, bus: Bus) -> f32 {
        let b = if bus == Bus::Master {
            1.0
        } else {
            clamp_unit(self.get(bus))
        };
        clamp_unit(self.master) * b
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayParams {
    pub bus: Bus,
    pub volume: f32,
    pub pan: f32,
    pub looping: bool,
}

pub fn pan_from_world_x(sound_x: f32, listener_x: f32, half_width: f32) -> f32 {
    let d = sound_x - listener_x;
    if !(d.is_finite() && half_width.is_finite() && half_width > 0.0) {
        return 0.0;
    }
    (d / half_width).clamp(-1.0, 1.0)
}

/// Equal-power stereo gains `[left, right]` for mono sources.
///
/// At the centre (`pan = 0.0`), both channels receive `1 / sqrt(2)` (about -3 dB) so the summed
/// acoustic power (`L^2 + R^2 = 1`) stays constant as a mono source pans across the stereo field.
pub fn pan_gains(pan: f32) -> [f32; 2] {
    let angle = (clamp_finite(pan, -1.0, 1.0) + 1.0) * FRAC_PI_4;
    [angle.cos(), angle.sin()]
}

/// Balance-law gains `[left, right]` for stereo sources.
///
/// At the centre (`pan = 0.0`), both channels stay at unity `[1.0, 1.0]` (0 dB) so stereo audio
/// is not attenuated by 3 dB. Panning left attenuates the right channel toward 0 and vice versa.
pub fn stereo_balance_gains(pan: f32) -> [f32; 2] {
    let p = clamp_finite(pan, -1.0, 1.0);
    [1.0 - p.max(0.0), 1.0 + p.min(0.0)]
}

struct Voice {
    sound: Arc<SoundData>,
    params: PlayParams,
    pos: f64,
    started_at: u64,
}

fn mix_voice(v: &mut Voice, out: &mut [f32], out_rate: u32, volumes: BusVolumes) -> bool {
    let frames = v.sound.frames();
    if frames == 0 {
        return false;
    }
    let step = f64::from(v.sound.sample_rate) / f64::from(out_rate.max(1));
    let gain = volumes.effective(v.params.bus) * clamp_unit(v.params.volume);
    let raw_pan = if v.sound.channels == 1 {
        pan_gains(v.params.pan)
    } else {
        stereo_balance_gains(v.params.pan)
    };
    let pan = raw_pan.map(|p| p * gain);
    let (s, ch) = (&v.sound.samples, usize::from(v.sound.channels));
    let at = |i: usize| [s[i * ch], s[i * ch + ch - 1]];
    for chunk in out.chunks_exact_mut(2) {
        if v.pos >= frames as f64 && !v.params.looping {
            return false;
        }
        v.pos %= frames as f64;
        let (i0, frac) = (v.pos as usize, (v.pos - v.pos.floor()) as f32);
        let i1 = [(i0 + 1).min(frames - 1), (i0 + 1) % frames][usize::from(v.params.looping)];
        let (a, b) = (at(i0), at(i1));
        for c in 0..2 {
            chunk[c] += (a[c] + (b[c] - a[c]) * frac) * pan[c];
        }
        v.pos += step;
    }
    v.params.looping || v.pos < frames as f64
}

pub struct Mixer {
    sample_rate: u32,
    volumes: BusVolumes,
    voices: Vec<Voice>,
    music: Option<Voice>,
    next_voice_seq: u64,
}

impl Default for Mixer {
    fn default() -> Mixer {
        Self::new(48_000)
    }
}

impl Mixer {
    pub fn new(sample_rate: u32) -> Mixer {
        Self {
            sample_rate: sample_rate.max(1),
            volumes: BusVolumes::default(),
            voices: Vec::with_capacity(MAX_VOICES),
            music: None,
            next_voice_seq: 0,
        }
    }
    pub fn play_one_shot(&mut self, sound: Arc<SoundData>, params: PlayParams) {
        if sound.frames() > 0 {
            if self.voices.len() >= MAX_VOICES
                && let Some((oldest_idx, _)) = self
                    .voices
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, v)| v.started_at)
            {
                self.voices.swap_remove(oldest_idx);
            }
            let started_at = self.next_voice_seq;
            self.next_voice_seq = self.next_voice_seq.wrapping_add(1);
            self.voices.push(Voice {
                sound,
                params,
                pos: 0.0,
                started_at,
            });
        }
    }
    pub fn play_music(&mut self, sound: Arc<SoundData>, volume: f32) {
        let params = PlayParams {
            bus: Bus::Music,
            volume: clamp_unit(volume),
            pan: 0.0,
            looping: true,
        };
        self.music = (sound.frames() > 0).then_some(Voice {
            sound,
            params,
            pos: 0.0,
            started_at: 0,
        });
    }
    pub fn stop_music(&mut self) {
        self.music = None;
    }
    pub fn set_volume(&mut self, bus: Bus, volume: f32) {
        self.volumes.set(bus, volume);
    }
    pub fn volume(&self, bus: Bus) -> f32 {
        self.volumes.get(bus)
    }
    pub fn active_voices(&self) -> usize {
        self.voices.len() + usize::from(self.music.is_some())
    }
    pub fn voice_capacity(&self) -> usize {
        self.voices.capacity()
    }
    pub fn render_stereo(&mut self, out: &mut [f32]) {
        out.fill(0.0);
        let (r, v) = (self.sample_rate, self.volumes);
        if let Some(m) = &mut self.music {
            mix_voice(m, out, r, v);
        }
        let mut i = 0;
        while i < self.voices.len() {
            if mix_voice(&mut self.voices[i], out, r, v) {
                i += 1;
            } else {
                self.voices.swap_remove(i);
            }
        }
        out.iter_mut().for_each(|s| *s = s.clamp(-1.0, 1.0));
    }
}
