//! A presentation-only score. Section and cue keys are names and game event kinds respectively.
use crate::{AudioError, mixer::Fade};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Score {
    pub bpm: u16,
    pub beats_per_bar: u8,
    pub start: String,
    pub sections: BTreeMap<String, Section>,
    #[serde(default)]
    pub cues: BTreeMap<String, Cue>,
    /// Event whose integer value drives the mix from zero to one hundred.
    pub intensity: Option<String>,
    #[serde(default = "default_fade")]
    pub fade_seconds: f32,
}

fn default_fade() -> f32 {
    0.25
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Section {
    pub bars: u16,
    pub layers: Vec<Layer>,
}

impl Section {
    /// A validated section always has a layer. Preserve deliberate all-zero rests.
    pub(crate) fn fallback(&self) -> (&str, f32) {
        for endpoint in 0..2 {
            if let Some(layer) = self.layers.iter().find(|l| l.gain[endpoint] > 0.) {
                return (&layer.sound, layer.gain[endpoint]);
            }
        }
        (&self.layers[0].sound, 0.)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    pub sound: String,
    /// Linear gains at minimum and maximum intensity.
    #[serde(default = "unity")]
    pub gain: [f32; 2],
}
fn unity() -> [f32; 2] {
    [1.; 2]
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Boundary {
    #[default]
    Beat,
    Bar,
    End,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cue {
    pub section: Option<String>,
    #[serde(default)]
    pub when: Boundary,
    pub bridge: Option<String>,
    pub stinger: Option<String>,
}

impl Score {
    pub(crate) fn validate(&self, known: impl Fn(&str) -> bool) -> Result<(), AudioError> {
        if self.bpm == 0
            || self.beats_per_bar == 0
            || !self.fade_seconds.is_finite()
            || self.fade_seconds < 0.
        {
            return Err(AudioError::Config(
                "score needs positive tempo and meter and nonnegative fade".into(),
            ));
        }
        let section = |name: &str| {
            if !self.sections.contains_key(name) {
                return Err(AudioError::Config(format!("unknown score section {name}")));
            }
            Ok(())
        };
        let sound = |name: &str| {
            if known(name) {
                Ok(())
            } else {
                Err(AudioError::UnknownSound(name.into()))
            }
        };
        section(&self.start)?;
        for (name, s) in &self.sections {
            if name.trim().is_empty() || s.bars == 0 || !(1..=32).contains(&s.layers.len()) {
                return Err(AudioError::Config(format!("invalid score section {name}")));
            }
            for layer in &s.layers {
                sound(&layer.sound)?;
                if layer.gain.iter().any(|g| !(0.0..=1.0).contains(g)) {
                    return Err(AudioError::Config(format!("invalid gain in {name}")));
                }
            }
        }
        for (name, cue) in &self.cues {
            if let Some(target) = &cue.section {
                section(target)?;
                if let Some(bridge) = &cue.bridge {
                    section(bridge)?;
                }
            } else if cue.bridge.is_some() || cue.stinger.is_none() {
                return Err(AudioError::Config(format!(
                    "missing section for cue {name}"
                )));
            }
            if let Some(hit) = &cue.stinger {
                sound(hit)?;
            }
        }
        Ok(())
    }
}

use crate::{SoundData, mixer::clamp_unit};
use std::sync::Arc;

struct Stem {
    stopped: bool,
    fade: Option<Fade>,
    data: Arc<SoundData>,
    gain: [f32; 2],
}

#[derive(Clone, Copy)]
struct Change {
    when: Boundary,
    destination: usize,
    bridge: Option<usize>,
}

struct Trigger {
    change: Option<Change>,
    hit: Option<Arc<SoundData>>,
}

struct Hit {
    fade: Option<Fade>,
    data: Arc<SoundData>,
    elapsed: Option<u128>,
}

struct Loop {
    beats: u32,
    stems: Vec<Stem>,
}

/// Prepared, output-only playback state. All resources are resolved before rendering.
pub struct ScorePlayer {
    loops: Vec<Loop>,
    current: usize,
    meter: u32,
    cues: BTreeMap<String, Trigger>,
    pending: Option<Change>,
    after_bridge: Option<usize>,
    hits: Vec<Hit>,
    beat: u32,
    // The clock is a common multiple of the output rates seen so far.
    // Each frame advances clock / rate ticks, even across route changes.
    clock: u64,
    phase: u64,
    rate: u32,
    bpm: u16,
    fade: f32,
    intensity: f32,
    target: f32,
    remaining: u64,
}

fn resolve(
    bank: &BTreeMap<String, Arc<SoundData>>,
    name: &str,
) -> Result<Arc<SoundData>, AudioError> {
    bank.get(name)
        .filter(|s| matches!(s.channels, 1 | 2) && s.frames() > 0 && s.sample_rate > 0)
        .cloned()
        .ok_or_else(|| AudioError::UnknownSound(name.into()))
}

impl ScorePlayer {
    pub fn new(score: &Score, bank: &BTreeMap<String, Arc<SoundData>>) -> Result<Self, AudioError> {
        score.validate(|name| bank.contains_key(name))?;
        let mut loops = Vec::new();
        for section in score.sections.values() {
            let mut stems = Vec::new();
            for layer in &section.layers {
                stems.push(Stem {
                    stopped: false,
                    fade: None,
                    data: resolve(bank, &layer.sound)?,
                    gain: layer.gain,
                });
            }
            loops.push(Loop {
                beats: u32::from(section.bars) * u32::from(score.beats_per_bar),
                stems,
            });
        }
        let ids: BTreeMap<_, _> = score.sections.keys().zip(0..).collect();
        let mut cues = BTreeMap::new();
        for (kind, cue) in &score.cues {
            let change = cue.section.as_ref().map(|name| Change {
                when: cue.when,
                destination: ids[name],
                bridge: cue.bridge.as_ref().map(|b| ids[b]),
            });
            let hit = cue
                .stinger
                .as_ref()
                .map(|name| resolve(bank, name))
                .transpose()?;
            cues.insert(kind.clone(), Trigger { change, hit });
        }
        Ok(Self {
            loops,
            current: ids[&score.start],
            meter: u32::from(score.beats_per_bar),
            cues,
            pending: None,
            after_bridge: None,
            hits: Vec::with_capacity(8),
            beat: 0,
            phase: 0,
            clock: 0,
            rate: 0,
            bpm: score.bpm,
            fade: score.fade_seconds,
            intensity: 0.,
            target: 0.,
            remaining: 0,
        })
    }

    /// Latest section request wins. Up to eight stingers can overlap.
    pub fn cue(&mut self, kind: &str) {
        let Some(trigger) = self.cues.get(kind) else {
            return;
        };
        if trigger.change.is_some() {
            self.pending = trigger.change;
        }
        if let Some(data) = &trigger.hit {
            if self.hits.len() == 8 {
                self.hits.remove(0);
            }
            self.hits.push(Hit {
                fade: None,
                data: data.clone(),
                elapsed: None,
            });
        }
    }

    /// Leave already sounding notes alone while the music bus fades out.
    pub(crate) fn cancel_pending(&mut self) {
        self.pending = None;
        self.after_bridge = None;
        self.hits.retain(|hit| hit.elapsed.is_some());
    }

    pub(crate) fn fade_sound(&mut self, data: &Arc<SoundData>, seconds: f32, rate: u32) {
        let fade = |slot: &mut Option<Fade>| {
            if seconds > 0. {
                *slot = Some(Fade::down_from(*slot, seconds, rate));
                true
            } else {
                false
            }
        };
        for stem in &mut self.loops[self.current].stems {
            if Arc::ptr_eq(&stem.data, data) && !fade(&mut stem.fade) {
                stem.stopped = true;
            }
        }
        self.hits
            .retain_mut(|h| !Arc::ptr_eq(&h.data, data) || fade(&mut h.fade));
    }

    fn enter(&mut self, section: usize) {
        self.current = section;
        self.beat = 0;
        for stem in &mut self.loops[section].stems {
            stem.stopped = false;
            stem.fade = None;
        }
    }

    fn next_beat(&mut self) {
        for hit in &mut self.hits {
            hit.elapsed.get_or_insert(0);
        }
        self.beat += 1;
        let end = self.beat == self.loops[self.current].beats;
        if let Some(change) = self.pending.take_if(|change| match change.when {
            Boundary::Beat => true,
            Boundary::Bar => self.beat.is_multiple_of(self.meter),
            Boundary::End => end,
        }) {
            self.enter(change.bridge.unwrap_or(change.destination));
            self.after_bridge = change.bridge.map(|_| change.destination);
        } else if end {
            self.beat = 0;
            if let Some(destination) = self.after_bridge.take() {
                self.enter(destination);
            }
        }
    }

    /// Ramp to a normalized game value. Repeated events do not reset a ramp.
    pub fn set_intensity(&mut self, value: f32) {
        let target = clamp_unit(value);
        if target != self.target {
            self.target = target;
            self.remaining = (self.fade * self.clock as f32).round() as u64;
            if self.remaining == 0 && (self.rate != 0 || self.fade == 0.) {
                self.intensity = target;
            }
        }
    }

    fn change_rate(&mut self, rate: u32) {
        if self.rate == rate {
            return;
        }
        let hz = u64::from(rate);
        if self.clock == 0 {
            self.clock = hz;
            if self.intensity != self.target {
                self.remaining = (self.fade * rate as f32).round() as u64;
            }
        } else if !self.clock.is_multiple_of(hz) {
            let (mut a, mut b) = (self.clock, hz);
            while b != 0 {
                (a, b) = (b, a % b);
            }
            // Bound products even for a succession of unrelated prime rates.
            // If necessary rebase once to the new rate, rounding to the nearest tick.
            let clock = (self.clock / a)
                .checked_mul(hz)
                .filter(|&c| c <= 1_000_000_000_000)
                .unwrap_or(hz);
            let scale = |n: u128| {
                (n * u128::from(clock) + u128::from(self.clock / 2)) / u128::from(self.clock)
            };
            self.phase = scale(self.phase.into()) as u64;
            self.remaining = scale(self.remaining.into()).min(u64::MAX.into()) as u64;
            for hit in &mut self.hits {
                hit.elapsed = hit.elapsed.map(scale);
            }
            self.clock = clock;
        }
        if self.remaining == 0 {
            self.intensity = self.target;
        }
        self.rate = rate;
    }

    /// Add interleaved stereo. Each stem spans exactly its section, including silent stems.
    pub fn mix(&mut self, out: &mut [f32], rate: u32, volume: f32) {
        self.change_rate(rate.max(1));
        let unit = 60 * self.clock;
        let step = self.clock / u64::from(self.rate);
        let volume = clamp_unit(volume);
        for frame in out.chunks_exact_mut(2) {
            let section = &mut self.loops[self.current];
            let position =
                (self.beat as f64 + self.phase as f64 / unit as f64) / section.beats as f64;
            for stem in &mut section.stems {
                if stem.stopped {
                    continue;
                }
                let (level, alive) = Fade::advance(&mut stem.fade);
                let [low, high] = stem.gain;
                let gain = low + (high - low) * self.intensity;
                let data = &stem.data;
                let index = position * data.frames() as f64;
                add_sample(frame, data, index, gain * volume * level, true);
                stem.stopped = !alive;
            }
            self.hits.retain_mut(|hit| {
                let Some(elapsed) = &mut hit.elapsed else {
                    return true;
                };
                let (level, alive) = Fade::advance(&mut hit.fade);
                let hz = u128::from(hit.data.sample_rate);
                let end = hit.data.frames() as u128 * u128::from(self.clock);
                let pos = *elapsed * hz;
                if pos >= end {
                    return false;
                }
                add_sample(
                    frame,
                    &hit.data,
                    pos as f64 / self.clock as f64,
                    volume * level,
                    false,
                );
                *elapsed += u128::from(step);
                alive && *elapsed * hz < end
            });
            if self.remaining > 0 {
                let ticks = step.min(self.remaining);
                self.intensity +=
                    (self.target - self.intensity) * (ticks as f32 / self.remaining as f32);
                self.remaining -= ticks;
            }
            self.phase += u64::from(self.bpm) * step;
            while self.phase >= unit {
                self.phase -= unit;
                self.next_beat();
            }
        }
    }
}

fn add_sample(frame: &mut [f32], data: &SoundData, index: f64, gain: f32, looping: bool) {
    let stride = usize::from(data.channels);
    let a = index as usize % data.frames();
    let b = if looping {
        (a + 1) % data.frames()
    } else {
        (a + 1).min(data.frames() - 1)
    };
    for (channel, dst) in frame.iter_mut().enumerate() {
        let c = channel.min(stride - 1);
        let first = data.samples[a * stride + c];
        let next = data.samples[b * stride + c];
        *dst += (first + (next - first) * index.fract() as f32) * gain;
    }
}
