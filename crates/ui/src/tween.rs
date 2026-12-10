//! Presentation tweens (Fixed rule 18): progress along the engine's fixed easing curves (`fixed::ease`), on the
//! host's frame clock in milliseconds, turned into `f32` for drawing. Nothing here reaches the simulation.

use fixed::Fx;
use fixed::ease::{Ease as Curve, ease};

/// The fixed set of easings: in and out are quadratic, back-out passes its end and settles back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ease {
    Linear,
    In,
    Out,
    InOut,
    BackOut,
}

/// How long a tween runs and how it eases.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tween {
    pub duration_ms: u16,
    pub ease: Ease,
}

impl Tween {
    /// How far the tween has come `elapsed_ms` after its trigger: 0 at the start and 1 from its end on, eased
    /// on the fixed curve. Back-out passes 1 before settling.
    pub fn at(self, elapsed_ms: u64) -> f32 {
        let duration = u64::from(self.duration_ms);
        if elapsed_ms >= duration {
            return 1.0;
        }
        let t = Fx((elapsed_ms * 65_536 / duration) as i32);
        let curve = match self.ease {
            Ease::Linear => Curve::Linear,
            Ease::In => Curve::InQuad,
            Ease::Out => Curve::OutQuad,
            Ease::InOut => Curve::InOutQuad,
            Ease::BackOut => Curve::OutBack,
        };
        ease(curve, t).raw() as f32 / 65_536.0
    }

    /// Whether the tween has ended `elapsed_ms` after its trigger.
    pub fn done(self, elapsed_ms: u64) -> bool {
        elapsed_ms >= u64::from(self.duration_ms)
    }
}

/// A widget entering the tree rises into place and its fills fade in.
pub const APPEAR: Tween = Tween {
    duration_ms: 160,
    ease: Ease::Out,
};

/// A root leaving the tree sinks and its fills fade out.
pub const DISAPPEAR: Tween = Tween {
    duration_ms: 120,
    ease: Ease::In,
};

/// How far below its place, in virtual pixels, an appearing widget starts and a disappearing root ends.
pub const SLIDE: f32 = 12.0;
