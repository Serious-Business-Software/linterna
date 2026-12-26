//! Sixteen voices and the music, added up in whole numbers.

use super::Wave;
use alloc::vec::Vec;
use serde::Deserialize;

/// Samples a second, left and right.
pub const RATE: u32 = 44_100;
/// Sounds playing at once, the music not counted. One more takes the place of the oldest.
pub const VOICES: usize = 16;
/// Full volume. A volume of 1 in `audio.json` is this.
pub const FULL: u32 = 1 << 15;
/// Samples mixed at a time.
const BLOCK: usize = 128;

/// What a sound belongs to, as in `audio.json`. All of them are on the master bus.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Bus {
    Master,
    Music,
    Sfx,
}

/// One sound to start.
#[derive(Clone, Copy, Debug)]
pub struct Play {
    pub wave: Wave,
    /// A number of your own, for stopping it.
    pub sound: usize,
    /// Up to [`FULL`], before the volume of its bus.
    pub volume: u32,
    pub bus: Bus,
    pub looping: bool,
}

#[derive(Clone, Copy, Debug)]
struct Voice {
    play: Play,
    /// The sample it is at, and how far it is to the next in parts of 2^32.
    at: usize,
    part: u32,
    /// How far it goes for each sample of ours, in the same parts.
    step: u64,
    gain: i32,
}

/// Plays sounds into a buffer of left and right samples. It needs no memory once it is made.
#[derive(Debug)]
pub struct Mixer {
    /// The oldest first.
    voices: Vec<Voice>,
    music: Option<Voice>,
    volumes: [u32; 3],
    block: [[i32; 2]; BLOCK],
}

impl Mixer {
    /// A silent mixer. `volumes` are of the master, the music and the effects, up to [`FULL`].
    pub fn new(volumes: [u32; 3]) -> Mixer {
        Mixer {
            voices: Vec::with_capacity(VOICES),
            music: None,
            volumes: volumes.map(|volume| volume.min(FULL)),
            block: [[0; 2]; BLOCK],
        }
    }

    fn voice(&self, play: Play) -> Voice {
        let [master, music, sfx] = self.volumes;
        let bus = match play.bus {
            Bus::Master => FULL,
            Bus::Music => music,
            Bus::Sfx => sfx,
        };
        // A mono sound in the centre has half its power on each side, as on a computer: one over the square root of 2.
        let side = if play.wave.stereo() { FULL } else { 23_170 };
        let gain = [play.volume.min(FULL), bus, side];
        let gain = gain.into_iter().fold(master, |gain, by| (gain * by) >> 15);
        Voice {
            play,
            at: 0,
            part: 0,
            step: (u64::from(play.wave.rate()) << 32) / u64::from(RATE),
            gain: gain as i32,
        }
    }

    /// Starts a sound.
    pub fn play(&mut self, play: Play) {
        if self.voices.len() == VOICES {
            self.voices.remove(0);
        }
        self.voices.push(self.voice(play));
    }

    /// Makes a sound the music in place of what was, or stops the music.
    pub fn music(&mut self, play: Option<Play>) {
        self.music = play.map(|play| self.voice(play));
    }

    /// Stops every playing of one sound, as music too.
    pub fn stop(&mut self, sound: usize) {
        self.voices.retain(|voice| voice.play.sound != sound);
        self.music.take_if(|voice| voice.play.sound == sound);
    }

    /// Stops everything on a bus; on the master, everything.
    pub fn stop_bus(&mut self, bus: Bus) {
        let off = |play: &Play| bus == Bus::Master || play.bus == bus;
        self.voices.retain(|voice| !off(&voice.play));
        self.music.take_if(|_| bus != Bus::Sfx);
    }

    /// Sounds playing now, the music counted.
    pub fn playing(&self) -> usize {
        self.voices.len() + usize::from(self.music.is_some())
    }

    /// Writes the next samples, left and right. Where they add up to more than fits they stop at the loudest there is.
    pub fn mix(&mut self, out: &mut [[i16; 2]]) {
        for out in out.chunks_mut(BLOCK) {
            let block = &mut self.block[..out.len()];
            block.fill([0; 2]);
            self.voices.retain_mut(|voice| voice.add(block));
            self.music.take_if(|voice| !voice.add(block));
            for (out, sum) in out.iter_mut().zip(block) {
                *out = sum.map(|side| side.clamp(i16::MIN.into(), i16::MAX.into()) as i16);
            }
        }
    }
}

impl Voice {
    /// Adds its next samples to `out`, and gives whether there are more.
    fn add(&mut self, out: &mut [[i32; 2]]) -> bool {
        let Play { wave, looping, .. } = self.play;
        let frames = wave.frames();
        let after = |at: usize| match at + 1 {
            next if next < frames => next,
            _ if looping => 0,
            _ => at,
        };
        let (mut a, mut b) = (wave.at(self.at), wave.at(after(self.at)));
        for out in out {
            for side in 0..2 {
                let (from, to) = (i32::from(a[side]), i32::from(b[side]));
                // 17 bits by 15: it just fits.
                let sample = from + (((to - from) * (self.part >> 17) as i32) >> 15);
                out[side] += (sample * self.gain) >> 15;
            }
            let part = u64::from(self.part) + self.step;
            self.part = part as u32;
            let whole = (part >> 32) as usize;
            if whole > 0 {
                self.at += whole;
                if self.at >= frames {
                    if !looping {
                        return false;
                    }
                    self.at %= frames;
                }
                (a, b) = (wave.at(self.at), wave.at(after(self.at)));
            }
        }
        true
    }
}
