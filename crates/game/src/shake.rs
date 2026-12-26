//! Deterministic trauma screen shake, on its own or inside a [`Camera`](crate::Camera).

use fixed::{Fx, Vec2Fx, rand};
use serde::{Deserialize, Serialize};

use crate::{StateHasher, View};

/// Trauma that decays every tick and shakes the view by up to `trauma² × amplitude` per axis.
///
/// It is game state: it saves with serde (raw integers) and `hash_into` writes every field. The offset for a tick
/// depends only on the seed, the tick and the trauma, so two shakes fed the same trauma shake the same way.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenShake {
    shake_seed: u32,
    #[serde(with = "crate::serde_fx")]
    shake_amplitude: Fx,
    #[serde(with = "crate::serde_fx")]
    trauma_decay: Fx,
    #[serde(with = "crate::serde_fx")]
    trauma: Fx,
    shake_offset: [i64; 2],
}

impl Default for ScreenShake {
    /// Seed zero, one world unit of amplitude and a decay of one sixteenth per tick: a camera's default.
    fn default() -> Self {
        Self::new(0, Fx::ONE, Fx(Fx::ONE.raw() / 16))
    }
}

impl ScreenShake {
    /// The seed, the maximum offset in world units per axis, and the trauma lost per tick (clamped to one raw unit
    /// through one). Starts still.
    pub fn new(seed: u32, amplitude: Fx, decay: Fx) -> Self {
        let mut shake = Self {
            shake_seed: 0,
            shake_amplitude: Fx::ZERO,
            trauma_decay: Fx::ONE,
            trauma: Fx::ZERO,
            shake_offset: [0; 2],
        };
        shake.configure(seed, amplitude, decay);
        shake
    }

    /// Changes the seed, amplitude and decay, keeping the trauma and the current offset.
    pub fn configure(&mut self, seed: u32, amplitude: Fx, decay: Fx) {
        self.shake_seed = seed;
        self.shake_amplitude = amplitude.max(Fx::ZERO);
        self.trauma_decay = decay.clamp(Fx(1), Fx::ONE);
    }

    /// Adds trauma in `0..=1`, saturating the total at one.
    pub fn add_trauma(&mut self, amount: Fx) {
        self.trauma = self
            .trauma
            .add(amount.clamp(Fx::ZERO, Fx::ONE))
            .min(Fx::ONE);
    }

    /// Call once per simulation tick: samples this tick's offset from the trauma, then decays the trauma.
    pub fn tick(&mut self, tick: u64) {
        let amplitude = self.trauma.mul(self.trauma).mul(self.shake_amplitude);
        self.shake_offset = core::array::from_fn(|axis| {
            let bits = rand(
                self.shake_seed,
                tick as u32,
                (tick >> 32) as u32,
                axis as u32,
            );
            let unit = Fx::ONE.raw();
            let noise = Fx((bits & (2 * unit as u32 - 1)) as i32 - unit);
            i64::from(noise.mul(amplitude).raw())
        });
        self.trauma = self.trauma.sub(self.trauma_decay).max(Fx::ZERO);
    }

    /// The offset sampled at the last tick, in world units.
    pub fn offset(&self) -> Vec2Fx {
        Vec2Fx::new(
            Fx(self.shake_offset[0] as i32),
            Fx(self.shake_offset[1] as i32),
        )
    }

    /// `view` moved by [`offset`](Self::offset).
    pub fn apply(&self, view: View) -> View {
        View {
            center: view.center.offset(self.offset()),
            ..view
        }
    }

    /// The trauma left, in `0..=1`.
    pub fn trauma(&self) -> Fx {
        self.trauma
    }

    /// The seed, amplitude, decay, trauma and offset, in that order.
    pub fn hash_into(&self, h: &mut StateHasher) {
        h.write_u32(self.shake_seed);
        for fx in [self.shake_amplitude, self.trauma_decay, self.trauma] {
            h.write_fx(fx);
        }
        for v in self.shake_offset {
            h.write_u32(v as u32);
            h.write_u32((v >> 32) as u32);
        }
    }

    pub(crate) fn raw_offset(&self) -> [i64; 2] {
        self.shake_offset
    }

    /// The fields a camera hashes in its own order: amplitude, decay, trauma, then the seed.
    pub(crate) fn parts(&self) -> (Fx, Fx, Fx, u32) {
        (
            self.shake_amplitude,
            self.trauma_decay,
            self.trauma,
            self.shake_seed,
        )
    }
}
