//! Deterministic easing and interpolation on the tick clock.

use crate::Fx;

/// The shape of a fixed-point easing curve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ease {
    Linear,
    InQuad,
    OutQuad,
    InOutQuad,
    InCubic,
    OutCubic,
    InOutCubic,
    OutBack,
}

/// Evaluates a curve at `t` clamped to `0..=1`. All curves preserve the
/// endpoints. [`Ease::OutBack`] can overshoot one between them.
pub fn ease(kind: Ease, t: Fx) -> Fx {
    let t = t.clamp(Fx::ZERO, Fx::ONE);
    let complement = Fx::ONE.sub(t);
    match kind {
        Ease::Linear => t,
        Ease::InQuad => square(t),
        Ease::OutQuad => Fx::ONE.sub(square(complement)),
        Ease::InOutQuad => in_out(t, square),
        Ease::InCubic => cube(t),
        Ease::OutCubic => Fx::ONE.sub(cube(complement)),
        Ease::InOutCubic => in_out(t, cube),
        Ease::OutBack => {
            // The standard back coefficient, 1.70158 rounded to Q16.16.
            let back = Fx(111_515);
            Fx::ONE.add(square(complement).mul(back.sub(back.add(Fx::ONE).mul(complement))))
        }
    }
}

fn square(t: Fx) -> Fx {
    t.mul(t)
}

fn cube(t: Fx) -> Fx {
    t.mul(t).mul(t)
}

fn in_out(t: Fx, power: fn(Fx) -> Fx) -> Fx {
    if t.raw() < Fx::ONE.raw() / 2 {
        Fx(power(t.add(t)).raw() / 2)
    } else {
        let remaining = Fx::ONE.sub(t);
        Fx::ONE.sub(Fx(power(remaining.add(remaining)).raw() / 2))
    }
}

/// An interpolation from one value to another over an absolute tick interval.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tween {
    pub from: Fx,
    pub to: Fx,
    pub start_tick: u64,
    pub duration_ticks: u32,
    pub ease: Ease,
}

impl Tween {
    /// Samples the tween without changing it. Before the start it returns
    /// `from`. At and after completion it returns `to`. Overshoot beyond
    /// the representable range of `Fx` saturates.
    pub fn value_at(&self, tick: u64) -> Fx {
        if tick < self.start_tick {
            return self.from;
        }
        if self.done(tick) {
            return self.to;
        }

        let scale = i64::from(Fx::ONE.raw());
        let elapsed = (tick - self.start_tick) as i64;
        let progress = Fx((elapsed * scale / i64::from(self.duration_ticks)) as i32);
        let weight = i64::from(ease(self.ease, progress).raw());
        let from = i64::from(self.from.raw());
        let delta = i64::from(self.to.raw()) - from;
        let value = from + ((delta * weight) >> 16);
        Fx(value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32)
    }

    /// True once all duration ticks have elapsed. A zero-duration tween
    /// completes on its start tick.
    pub fn done(&self, tick: u64) -> bool {
        tick >= self.start_tick && tick - self.start_tick >= u64::from(self.duration_ticks)
    }
}
