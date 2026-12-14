//! Deterministic per-bus audio effects (allocated when set, never during rendering).

use crate::mixer::Bus;
use serde::{Deserialize, Serialize};

/// Maximum number of effects in one bus chain; extra effects passed to `set_effects` are ignored.
pub const MAX_BUS_EFFECTS: usize = 4;

const BIQUAD_Q: f64 = std::f64::consts::FRAC_1_SQRT_2;

/// One audio effect in a bus chain. Cutoffs are clamped to `[10 Hz, 0.45 * sample_rate]`, and non-finite parameters are treated as a bypass so rendering never produces NaN or infinity.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Effect {
    /// Second-order RBJ biquad low-pass filter (`Q = 0.7071`), one state per channel.
    LowPass { cutoff_hz: f32 },
    /// Second-order RBJ biquad high-pass filter (`Q = 0.7071`), one state per channel.
    HighPass { cutoff_hz: f32 },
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
    pub(crate) fn set(&mut self, bus: Bus, effects: &[Effect]) -> &[Effect] {
        let slot = &mut self.0[bus_index(bus)];
        slot.clear();
        slot.extend(effects.iter().copied().take(MAX_BUS_EFFECTS));
        slot.as_slice()
    }
    pub(crate) fn get(&self, bus: Bus) -> &[Effect] {
        &self.0[bus_index(bus)]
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
        let max_hz = (0.45 * fs).max(1.0);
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

    fn process_stereo(&mut self, interleaved: &mut [f32]) {
        for frame in interleaved.chunks_exact_mut(2) {
            for (c, sample) in frame.iter_mut().enumerate() {
                let x = f64::from(*sample);
                let y = self.b[0] * x + self.z[0][c];
                self.z[0][c] = self.b[1] * x - self.a[0] * y + self.z[1][c];
                self.z[1][c] = self.b[2] * x - self.a[1] * y;
                *sample = y as f32;
            }
        }
    }
}

enum EffectStage {
    Biquad(Biquad),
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
        }
    }

    fn process_stereo(&mut self, interleaved: &mut [f32]) {
        match self {
            Self::Biquad(b) => b.process_stereo(interleaved),
        }
    }
}

/// One bus's configured effect list and its preallocated DSP state.
#[derive(Default)]
pub(crate) struct BusEffects {
    specs: Vec<Effect>,
    stages: Vec<EffectStage>,
}

impl BusEffects {
    pub(crate) fn set(&mut self, effects: &[Effect], sample_rate: u32) {
        self.specs.clear();
        self.specs
            .extend(effects.iter().copied().take(MAX_BUS_EFFECTS));
        self.rebuild(sample_rate);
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
