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

#[derive(Clone, Copy, Default)]
struct Point {
    frame: u32,
    fraction: f32,
}

struct Loop {
    shared_stereo: bool,
    beats: u32,
    stems: Vec<Stem>,
}

/// Prepared, output-only playback state. All resources are resolved before rendering.
pub struct ScorePlayer {
    loops: Vec<Loop>,
    positions: Box<[Point]>,
    current: usize,
    meter: u32,
    cues: BTreeMap<String, Trigger>,
    pending: Option<Change>,
    after_bridge: Option<usize>,
    outgoing: Option<(usize, u32)>,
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
            let frames = stems[0].data.frames();
            let shared_stereo = stems.len() > 1
                && u32::try_from(frames).is_ok()
                && stems
                    .iter()
                    .all(|s| s.data.channels == 2 && s.data.frames() == frames);
            loops.push(Loop {
                shared_stereo,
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
            positions: if loops.iter().any(|s| s.shared_stereo) {
                vec![Point::default(); 512].into_boxed_slice()
            } else {
                Box::default()
            },
            loops,
            current: ids[&score.start],
            meter: u32::from(score.beats_per_bar),
            cues,
            pending: None,
            after_bridge: None,
            outgoing: None,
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
        if let Some(change) = trigger.change {
            // Reaffirming the current route cancels an intervening request.
            // Stingers remain independent of section scheduling.
            self.pending = (change.destination != self.current
                && self.after_bridge != Some(change.destination))
            .then_some(change);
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
        for index in [Some(self.current), self.outgoing.map(|(index, _)| index)]
            .into_iter()
            .flatten()
        {
            for stem in &mut self.loops[index].stems {
                if Arc::ptr_eq(&stem.data, data) && !fade(&mut stem.fade) {
                    stem.stopped = true;
                }
            }
        }
        self.hits
            .retain_mut(|h| !Arc::ptr_eq(&h.data, data) || fade(&mut h.fade));
    }

    fn enter(&mut self, section: usize) {
        // The old playhead shares the new beat's phase. At a section end
        // continue the old loop from its head for the duration of the blend.
        let old = &self.loops[self.current];
        self.outgoing = (self.current != section
            && old
                .stems
                .iter()
                .any(|s| blend_frames(s.data.sample_rate) > 0))
        .then_some((self.current, self.beat % old.beats));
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
        self.outgoing = None;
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
        self.mix_fading(out, rate, volume, &mut None);
    }

    pub(crate) fn mix_fading(
        &mut self,
        mut out: &mut [f32],
        rate: u32,
        volume: f32,
        fade: &mut Option<Fade>,
    ) -> bool {
        self.change_rate(rate.max(1));
        let unit = 60 * self.clock;
        let step = self.clock / u64::from(self.rate);
        let delta = u64::from(self.bpm) * step;
        let volume = clamp_unit(volume);
        // No section change or stinger start can occur inside a run.
        while out.len() >= 2 {
            let until_beat = (unit - self.phase).div_ceil(delta);
            let mut n = (out.len() / 2).min(until_beat.min(512) as usize);
            let mut gains = Gains {
                volume,
                intensity: self.intensity,
                ramp: None,
            };
            let mut alive = true;
            let mut values;
            if self.remaining != 0 || fade.is_some() {
                values = [[0.; 2]; 512];
                for (i, v) in values[..n].iter_mut().enumerate() {
                    let (level, keep) = Fade::advance(fade);
                    *v = [self.intensity, volume * level];
                    if !keep {
                        n = i + 1;
                        alive = false;
                        break;
                    }
                    if self.remaining > 0 {
                        let ticks = step.min(self.remaining);
                        self.intensity +=
                            (self.target - self.intensity) * (ticks as f32 / self.remaining as f32);
                        self.remaining -= ticks;
                    }
                }
                gains.ramp = Some(&values[..n]);
            }
            let (block, rest) = out.split_at_mut(n * 2);
            let hit_gains = gains;
            let mut incoming;
            if let Some((index, beat)) = self.outgoing {
                // Keep stingers outside the section envelope. A short last
                // run may include frames beyond the end of the blend.
                incoming = [[0.; 2]; 512];
                let span = (blend_frames(self.rate) * delta).min(unit);
                let old = &mut self.loops[index];
                for (i, frame) in block.chunks_exact_mut(2).enumerate() {
                    let phase = self.phase + i as u64 * delta;
                    let [intensity, vol] = hit_gains.at(i);
                    if phase >= span {
                        self.outgoing = None;
                        incoming[i] = [intensity, vol];
                        continue;
                    }
                    let t = phase as f32 / span as f32;
                    let weight = t * t * (3. - 2. * t);
                    incoming[i] = [intensity, vol * weight];
                    let pos = (beat as f64 + phase as f64 / unit as f64) / old.beats as f64;
                    for stem in &mut old.stems {
                        if stem.stopped {
                            continue;
                        }
                        let (level, keep) = Fade::advance(&mut stem.fade);
                        stem.stopped = !keep;
                        let [low, high] = stem.gain;
                        let gain = (low + (high - low) * intensity) * vol * (1. - weight) * level;
                        if gain != 0. {
                            add_sample(
                                frame,
                                &stem.data,
                                pos * stem.data.frames() as f64,
                                gain,
                                true,
                            );
                        }
                    }
                }
                gains.ramp = Some(&incoming[..n]);
            }
            let section = &mut self.loops[self.current];
            let elapsed = u128::from(self.beat) * u128::from(unit) + u128::from(self.phase);
            let duration = u128::from(section.beats) * u128::from(unit);
            let stride = u128::from(delta);
            let direct = duration.is_multiple_of(stride) && elapsed.is_multiple_of(stride);
            let mut prepared = false;
            for stem in &mut section.stems {
                if stem.stopped {
                    continue;
                }
                let [low, high] = stem.gain;
                let gain = (low + (high - low) * gains.intensity) * volume;
                let fixed = gains.ramp.is_none() && stem.fade.is_none();
                if stem.fade.is_none()
                    && (volume == 0. || [low, high] == [0., 0.] || (fixed && gain == 0.))
                {
                    continue;
                }
                let data = &stem.data;
                let frames = data.frames();
                let aligned = direct && frames as u128 * stride == duration;
                if aligned && stem.fade.is_none() {
                    let start = (elapsed / stride) as usize;
                    if let Some(ramp) = gains.ramp {
                        add_ramp(block, data, start, ramp, stem.gain);
                    } else {
                        add_run(block, data, start, gain);
                    }
                    continue;
                }
                // Use the output frame as the coordinate for exact subdivisions
                // (e.g. half-rate material), avoiding a nearly integral position.
                let (base, increment, scale) =
                    if direct && (duration / stride).is_multiple_of(frames as u128) {
                        (
                            (elapsed / stride) as f64,
                            1.,
                            frames as f64 / (duration / stride) as f64,
                        )
                    } else {
                        (
                            elapsed as f64,
                            delta as f64,
                            frames as f64 / duration as f64,
                        )
                    };
                let position = |i: usize| {
                    let x = (base + i as f64 * increment) * scale;
                    Point {
                        frame: (x as u32).min(frames as u32 - 1),
                        fraction: x.fract() as f32,
                    }
                };
                if section.shared_stereo && stem.fade.is_none() {
                    let points = &mut self.positions[..n];
                    if !prepared {
                        for (i, point) in points.iter_mut().enumerate() {
                            *point = position(i);
                        }
                        prepared = true;
                    }
                    let input = data.samples.as_chunks::<2>().0;
                    let output = block.as_chunks_mut::<2>().0;
                    if let Some(ramp) = gains.ramp {
                        for ((dst, &point), &[intensity, vol]) in
                            output.iter_mut().zip(points.iter()).zip(ramp)
                        {
                            point.mix(input, dst, (low + (high - low) * intensity) * vol);
                        }
                    } else {
                        for (dst, &point) in output.iter_mut().zip(points.iter()) {
                            point.mix(input, dst, gain);
                        }
                    }
                    continue;
                }
                if fixed && data.channels == 2 && u32::try_from(frames).is_ok() {
                    let input = data.samples.as_chunks::<2>().0;
                    for (i, dst) in block.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                        position(i).mix(input, dst, gain);
                    }
                    continue;
                }
                if fixed {
                    for (i, frame) in block.chunks_exact_mut(2).enumerate() {
                        let index = (base + i as f64 * increment) * scale;
                        add_sample(frame, data, index, gain, true);
                    }
                    continue;
                }
                for (i, frame) in block.chunks_exact_mut(2).enumerate() {
                    let (level, keep) = Fade::advance(&mut stem.fade);
                    let [intensity, vol] = gains.at(i);
                    let gain = (low + (high - low) * intensity) * vol * level;
                    if gain != 0. {
                        let index = if aligned {
                            (elapsed / stride) as f64 + i as f64
                        } else {
                            (base + i as f64 * increment) * scale
                        };
                        add_sample(frame, data, index, gain, true);
                    }
                    if !keep {
                        stem.stopped = true;
                        break;
                    }
                }
            }
            self.hits.retain_mut(|hit| {
                let Some(time) = &mut hit.elapsed else {
                    return true;
                };
                let hz = u128::from(hit.data.sample_rate);
                let end = hit.data.frames() as u128 * u128::from(self.clock);
                let clock = u128::from(self.clock);
                let pos = *time * hz;
                if pos >= end {
                    return false;
                }
                if hit.data.sample_rate == rate && pos.is_multiple_of(clock) && hit.fade.is_none() {
                    let start = (pos / clock) as usize;
                    let len = n.min(hit.data.frames() - start);
                    if let Some(ramp) = hit_gains.ramp {
                        add_ramp(
                            &mut block[..2 * len],
                            &hit.data,
                            start,
                            &ramp[..len],
                            [1.; 2],
                        );
                    } else if volume != 0. {
                        add_run(&mut block[..2 * len], &hit.data, start, volume);
                    }
                    *time += u128::from(step) * len as u128;
                    return start + len < hit.data.frames();
                }
                for (i, frame) in block.chunks_exact_mut(2).enumerate() {
                    let (level, keep) = Fade::advance(&mut hit.fade);
                    add_sample(
                        frame,
                        &hit.data,
                        (*time * hz) as f64 / self.clock as f64,
                        hit_gains.at(i)[1] * level,
                        false,
                    );
                    *time += u128::from(step);
                    if !keep || *time * hz >= end {
                        return false;
                    }
                }
                true
            });
            if !alive {
                return false;
            }
            self.phase += delta * n as u64;
            while self.phase >= unit {
                self.phase -= unit;
                self.next_beat();
            }
            out = rest;
        }
        true
    }
}

// Six milliseconds, rounded to source or output frame resolution.
fn blend_frames(rate: u32) -> u64 {
    (u64::from(rate) * 6 + 500) / 1000
}

#[derive(Clone, Copy)]
struct Gains<'a> {
    volume: f32,
    intensity: f32,
    ramp: Option<&'a [[f32; 2]]>,
}
impl Gains<'_> {
    fn at(&self, i: usize) -> [f32; 2] {
        self.ramp.map_or([self.intensity, self.volume], |r| r[i])
    }
}

// All aligned stems use the same sample clock and precomputed controls.
fn add_ramp(
    out: &mut [f32],
    data: &SoundData,
    start: usize,
    ramp: &[[f32; 2]],
    [low, high]: [f32; 2],
) {
    let level = |[intensity, volume]: [f32; 2]| (low + (high - low) * intensity) * volume;
    let dst = out.chunks_exact_mut(2);
    if data.channels == 2 {
        let input = data.samples[2 * start..].chunks_exact(2);
        for ((frame, src), &control) in dst.zip(input).zip(ramp) {
            let gain = level(control);
            frame[0] += src[0] * gain;
            frame[1] += src[1] * gain;
        }
    } else {
        for ((frame, &src), &control) in dst.zip(&data.samples[start..]).zip(ramp) {
            let value = src * level(control);
            frame[0] += value;
            frame[1] += value;
        }
    }
}

fn add_run(out: &mut [f32], data: &SoundData, start: usize, gain: f32) {
    if data.channels == 2 {
        let input = &data.samples[start * 2..start * 2 + out.len()];
        for (dst, &src) in out.iter_mut().zip(input) {
            *dst += src * gain;
        }
    } else {
        for (frame, &src) in out.chunks_exact_mut(2).zip(&data.samples[start..]) {
            let value = src * gain;
            frame[0] += value;
            frame[1] += value;
        }
    }
}

#[inline]
fn add_sample(frame: &mut [f32], data: &SoundData, index: f64, gain: f32, looping: bool) {
    let stride = usize::from(data.channels);
    let a = (index as usize).min(data.frames() - 1);
    let b = if a + 1 < data.frames() {
        a + 1
    } else if looping {
        0
    } else {
        a
    };
    let frac = index.fract() as f32;
    let sample = |c: usize| {
        let first = data.samples[a * stride + c];
        let next = data.samples[b * stride + c];
        (first + (next - first) * frac) * gain
    };
    let left = sample(0);
    frame[0] += left;
    frame[1] += if stride == 1 { left } else { sample(1) };
}

impl Point {
    #[inline]
    fn mix(self, input: &[[f32; 2]], dst: &mut [f32; 2], gain: f32) {
        let i = self.frame as usize;
        let a = input[i];
        let b = input[if i + 1 == input.len() { 0 } else { i + 1 }];
        for c in 0..2 {
            dst[c] += (a[c] + (b[c] - a[c]) * self.fraction) * gain;
        }
    }
}
