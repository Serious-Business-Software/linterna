//! Deterministic per-bus audio effects (allocated when set, never during rendering).

use crate::mixer::Bus;
use serde::{Deserialize, Serialize};

/// Maximum number of effects in one bus chain; extra effects passed to `set_effects` are ignored.
pub const MAX_BUS_EFFECTS: usize = 4;

const BIQUAD_Q: f64 = std::f64::consts::FRAC_1_SQRT_2;
const MAX_EFFECT_SAMPLE_RATE: u32 = 384_000;
const COMB_TUNINGS: [usize; 4] = [1116, 1188, 1277, 1356];
const ALLPASS_TUNINGS: [usize; 2] = [556, 441];
const STEREO_SPREAD: usize = 23;
const REVERB_REF_RATE: f64 = 44_100.0;
const REVERB_INPUT_GAIN: f32 = 0.05;

fn flush_subnormal(v: f32) -> f32 {
    if !v.is_finite() || v.abs() < 1e-20 {
        0.0
    } else {
        v
    }
}

fn flush_subnormal_f64(v: f64) -> f64 {
    if !v.is_finite() || v.abs() < 1e-30 {
        0.0
    } else {
        v
    }
}

fn scaled_delay(base: usize, sample_rate: u32) -> usize {
    let rate = sample_rate.clamp(1, MAX_EFFECT_SAMPLE_RATE);
    ((base as f64 * f64::from(rate) / REVERB_REF_RATE).round() as usize).max(1)
}

/// One audio effect in a bus chain. Parameters are clamped to their valid ranges, and non-finite parameters are treated as a bypass so rendering never produces NaN or infinity.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Effect {
    /// Second-order RBJ biquad low-pass filter (`Q = 1/sqrt(2)`), cutoff clamped to `[10 Hz, 0.45 * sample_rate]`, one state per channel.
    LowPass { cutoff_hz: f32 },
    /// Second-order RBJ biquad high-pass filter (`Q = 1/sqrt(2)`), cutoff clamped to `[10 Hz, 0.45 * sample_rate]`, one state per channel.
    HighPass { cutoff_hz: f32 },
    /// Feedback delay line: `delay_ms` clamped to `1..=2000`, `feedback` to `0..=0.95`, `mix` to `0..=1`. An impulse outputs `1 - mix` dry, `mix` on the first repeat at `delay_ms`, and `mix * feedback^(k - 1)` on repeat `k`.
    Echo {
        delay_ms: f32,
        feedback: f32,
        mix: f32,
    },
    /// Small Freeverb-style stereo reverb (4 parallel lowpass-feedback combs and 2 series all-passes per channel): `room`, `damping`, and `mix` are clamped to `0..=1`.
    Reverb { room: f32, damping: f32, mix: f32 },
}

impl Effect {
    /// Returns true when every parameter of the effect is finite (non-finite effects act as a bypass).
    pub fn is_finite(self) -> bool {
        match self {
            Self::LowPass { cutoff_hz } | Self::HighPass { cutoff_hz } => cutoff_hz.is_finite(),
            Self::Echo {
                delay_ms,
                feedback,
                mix,
            } => delay_ms.is_finite() && feedback.is_finite() && mix.is_finite(),
            Self::Reverb { room, damping, mix } => {
                room.is_finite() && damping.is_finite() && mix.is_finite()
            }
        }
    }
}

pub(crate) fn bus_index(bus: Bus) -> usize {
    match bus {
        Bus::Master => 0,
        Bus::Music => 1,
        Bus::Sfx => 2,
    }
}

/// Per-bus effect specifications clamped to `MAX_BUS_EFFECTS`, shared by backends that store them.
#[derive(Clone, Debug, Default)]
pub(crate) struct BusEffectSpecs([Vec<Effect>; 3]);

impl BusEffectSpecs {
    pub(crate) fn set(&mut self, bus: Bus, effects: &[Effect]) {
        let slot = &mut self.0[bus_index(bus)];
        slot.clear();
        slot.extend(effects.iter().copied().take(MAX_BUS_EFFECTS));
    }
    pub(crate) fn get(&self, bus: Bus) -> &[Effect] {
        &self.0[bus_index(bus)]
    }
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn has_active(&self, bus: Bus) -> bool {
        self.get(bus).iter().copied().any(Effect::is_finite)
    }
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn any_active_for(&self, bus: Bus) -> bool {
        self.has_active(bus) || self.has_active(Bus::Master)
    }
}

#[derive(Clone, Copy, Debug)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    z: [[f64; 2]; 2],
}

impl Biquad {
    fn new(cutoff_hz: f32, sample_rate: u32, high_pass: bool) -> Option<Self> {
        if !cutoff_hz.is_finite() {
            return None;
        }
        let fs = f64::from(sample_rate.max(1));
        let max_hz = 0.45 * fs;
        let fc = f64::from(cutoff_hz).clamp(10.0_f64.min(max_hz), max_hz);
        let w0 = std::f64::consts::TAU * fc / fs;
        let (cos_w0, alpha) = (w0.cos(), w0.sin() / (2.0 * BIQUAD_Q));
        let (c, sign) = if high_pass {
            (1.0 + cos_w0, -1.0)
        } else {
            (1.0 - cos_w0, 1.0)
        };
        let inv_a0 = 1.0 / (1.0 + alpha);
        Some(Self {
            b: [c * 0.5 * inv_a0, sign * c * inv_a0, c * 0.5 * inv_a0],
            a: [(-2.0 * cos_w0) * inv_a0, (1.0 - alpha) * inv_a0],
            z: [[0.0; 2]; 2],
        })
    }

    /// Moves the cutoff, keeping the filter's history so a sweep does not click.
    fn retune(&mut self, cutoff_hz: f32, sample_rate: u32, high_pass: bool) {
        if let Some(next) = Self::new(cutoff_hz, sample_rate, high_pass) {
            (self.b, self.a) = (next.b, next.a);
        }
    }

    fn process_stereo(&mut self, interleaved: &mut [f32]) {
        for frame in interleaved.chunks_exact_mut(2) {
            for (c, sample) in frame.iter_mut().enumerate() {
                let raw = f64::from(*sample);
                let x = if raw.is_finite() { raw } else { 0.0 };
                let y = self.b[0] * x + self.z[0][c];
                self.z[0][c] = flush_subnormal_f64(self.b[1] * x - self.a[0] * y + self.z[1][c]);
                self.z[1][c] = flush_subnormal_f64(self.b[2] * x - self.a[1] * y);
                *sample = y as f32;
            }
        }
    }
}

struct Echo {
    buf: Vec<[f32; 2]>,
    pos: usize,
    feedback: f32,
    mix: f32,
}

impl Echo {
    fn new(delay_ms: f32, feedback: f32, mix: f32, sample_rate: u32) -> Option<Self> {
        if !(delay_ms.is_finite() && feedback.is_finite() && mix.is_finite()) {
            return None;
        }
        let delay_ms = delay_ms.clamp(1.0, 2_000.0);
        let rate = sample_rate.clamp(1, MAX_EFFECT_SAMPLE_RATE);
        let len = ((f64::from(delay_ms) * 0.001 * f64::from(rate)).round() as usize).max(1);
        Some(Self {
            buf: vec![[0.0; 2]; len],
            pos: 0,
            feedback: feedback.clamp(0.0, 0.95),
            mix: mix.clamp(0.0, 1.0),
        })
    }

    fn process_stereo(&mut self, interleaved: &mut [f32]) {
        let dry = 1.0 - self.mix;
        for frame in interleaved.chunks_exact_mut(2) {
            let delayed = self.buf[self.pos];
            self.buf[self.pos] = [
                flush_subnormal(frame[0] + delayed[0] * self.feedback),
                flush_subnormal(frame[1] + delayed[1] * self.feedback),
            ];
            self.pos += 1;
            if self.pos >= self.buf.len() {
                self.pos = 0;
            }
            frame[0] = frame[0] * dry + delayed[0] * self.mix;
            frame[1] = frame[1] * dry + delayed[1] * self.mix;
        }
    }
}

struct Comb {
    buf: Vec<f32>,
    pos: usize,
    filter_store: f32,
}

impl Comb {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(1)],
            pos: 0,
            filter_store: 0.0,
        }
    }

    fn process(&mut self, input: f32, feedback: f32, damp1: f32, damp2: f32) -> f32 {
        let out = self.buf[self.pos];
        self.filter_store = flush_subnormal(out * damp2 + self.filter_store * damp1);
        self.buf[self.pos] = flush_subnormal(input + self.filter_store * feedback);
        self.pos += 1;
        if self.pos >= self.buf.len() {
            self.pos = 0;
        }
        out
    }
}

struct AllPass {
    buf: Vec<f32>,
    pos: usize,
}

impl AllPass {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(1)],
            pos: 0,
        }
    }

    fn process(&mut self, input: f32) -> f32 {
        let buffered = self.buf[self.pos];
        let next = flush_subnormal(input + buffered * 0.5);
        self.buf[self.pos] = next;
        self.pos += 1;
        if self.pos >= self.buf.len() {
            self.pos = 0;
        }
        buffered - next * 0.5
    }
}

struct ReverbChannel {
    combs: [Comb; 4],
    allpasses: [AllPass; 2],
}

impl ReverbChannel {
    fn new(sample_rate: u32, spread: usize) -> Self {
        Self {
            combs: COMB_TUNINGS.map(|len| Comb::new(scaled_delay(len + spread, sample_rate))),
            allpasses: ALLPASS_TUNINGS
                .map(|len| AllPass::new(scaled_delay(len + spread, sample_rate))),
        }
    }

    fn process(&mut self, input: f32, feedback: f32, damp1: f32, damp2: f32) -> f32 {
        let mut sum = 0.0f32;
        for comb in &mut self.combs {
            sum += comb.process(input, feedback, damp1, damp2);
        }
        for ap in &mut self.allpasses {
            sum = ap.process(sum);
        }
        sum
    }
}

struct Reverb {
    channels: [ReverbChannel; 2],
    feedback: f32,
    damp1: f32,
    damp2: f32,
    mix: f32,
}

impl Reverb {
    fn new(room: f32, damping: f32, mix: f32, sample_rate: u32) -> Option<Self> {
        if !(room.is_finite() && damping.is_finite() && mix.is_finite()) {
            return None;
        }
        let feedback = 0.70 + 0.28 * room.clamp(0.0, 1.0);
        let damp1 = 0.4 * damping.clamp(0.0, 1.0);
        Some(Self {
            channels: [
                ReverbChannel::new(sample_rate, 0),
                ReverbChannel::new(sample_rate, STEREO_SPREAD),
            ],
            feedback,
            damp1,
            damp2: 1.0 - damp1,
            mix: mix.clamp(0.0, 1.0),
        })
    }

    fn process_stereo(&mut self, interleaved: &mut [f32]) {
        let dry = 1.0 - self.mix;
        for frame in interleaved.chunks_exact_mut(2) {
            let input = (frame[0] + frame[1]) * 0.5 * REVERB_INPUT_GAIN;
            for (c, sample) in frame.iter_mut().enumerate() {
                let wet = self.channels[c].process(input, self.feedback, self.damp1, self.damp2);
                *sample = *sample * dry + wet * self.mix;
            }
        }
    }
}

enum EffectStage {
    Biquad(Biquad),
    Echo(Echo),
    Reverb(Box<Reverb>),
}

impl EffectStage {
    fn from_effect(effect: Effect, sample_rate: u32) -> Option<Self> {
        match effect {
            Effect::LowPass { cutoff_hz } => {
                Biquad::new(cutoff_hz, sample_rate, false).map(Self::Biquad)
            }
            Effect::HighPass { cutoff_hz } => {
                Biquad::new(cutoff_hz, sample_rate, true).map(Self::Biquad)
            }
            Effect::Echo {
                delay_ms,
                feedback,
                mix,
            } => Echo::new(delay_ms, feedback, mix, sample_rate).map(Self::Echo),
            Effect::Reverb { room, damping, mix } => {
                Reverb::new(room, damping, mix, sample_rate).map(|r| Self::Reverb(Box::new(r)))
            }
        }
    }

    fn process_stereo(&mut self, interleaved: &mut [f32]) {
        match self {
            Self::Biquad(b) => b.process_stereo(interleaved),
            Self::Echo(e) => e.process_stereo(interleaved),
            Self::Reverb(r) => r.process_stereo(interleaved),
        }
    }
}

/// Whether a chain of `old` can become `new` without losing state: the same length, every effect finite (so each
/// has its own stage), and each pair equal or the same kind of filter with another cutoff.
pub(crate) fn updates_in_place(old: &[Effect], new: &[Effect]) -> bool {
    let new = &new[..new.len().min(MAX_BUS_EFFECTS)];
    old.len() == new.len()
        && old.iter().chain(new).all(|e| e.is_finite())
        && old.iter().zip(new).all(|pair| match pair {
            (Effect::LowPass { .. }, Effect::LowPass { .. }) => true,
            (Effect::HighPass { .. }, Effect::HighPass { .. }) => true,
            (a, b) => a == b,
        })
}

/// One bus's configured effect list and its preallocated DSP state.
#[derive(Default)]
pub(crate) struct BusEffects {
    specs: Vec<Effect>,
    stages: Vec<EffectStage>,
}

impl BusEffects {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn from_slice(effects: &[Effect], sample_rate: u32) -> Self {
        let mut chain = Self::default();
        chain.set(effects, sample_rate);
        chain
    }
    /// Replaces the chain with `effects` (the first `MAX_BUS_EFFECTS`) and resets its state.
    pub(crate) fn set(&mut self, effects: &[Effect], sample_rate: u32) {
        self.specs.clear();
        self.specs
            .extend(effects.iter().copied().take(MAX_BUS_EFFECTS));
        self.rebuild(sample_rate);
    }

    /// `set`, keeping state where it can: the same chain changes nothing, and one that differs only in filter
    /// cutoffs ([`updates_in_place`]) retunes those filters without allocating; anything else is `set`.
    pub(crate) fn update(&mut self, effects: &[Effect], sample_rate: u32) {
        let effects = &effects[..effects.len().min(MAX_BUS_EFFECTS)];
        if updates_in_place(&self.specs, effects) {
            for ((stage, spec), &next) in self.stages.iter_mut().zip(&mut self.specs).zip(effects) {
                match (stage, next) {
                    (EffectStage::Biquad(b), Effect::LowPass { cutoff_hz }) if *spec != next => {
                        b.retune(cutoff_hz, sample_rate, false)
                    }
                    (EffectStage::Biquad(b), Effect::HighPass { cutoff_hz }) if *spec != next => {
                        b.retune(cutoff_hz, sample_rate, true)
                    }
                    _ => {}
                }
                *spec = next;
            }
            return;
        }
        self.set(effects, sample_rate);
    }
    pub(crate) fn rebuild(&mut self, sample_rate: u32) {
        self.stages.clear();
        self.stages.extend(
            self.specs
                .iter()
                .filter_map(|&e| EffectStage::from_effect(e, sample_rate)),
        );
    }
    pub(crate) fn specs(&self) -> &[Effect] {
        &self.specs
    }
    pub(crate) fn is_active(&self) -> bool {
        !self.stages.is_empty()
    }
    pub(crate) fn process_stereo(&mut self, interleaved: &mut [f32]) {
        for stage in &mut self.stages {
            stage.process_stereo(interleaved);
        }
    }
}
