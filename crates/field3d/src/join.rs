//! How two shapes become one. Each way keeps the rule of [`crate::solid`]: when neither part claims to be farther from
//! its surface than it is, the whole does not either.

use crate::raw;
use fixed::Fx;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    Union,
    Subtract,
    Intersect,
    Inlay,
}

/// Takes the last two shapes and gives one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Join {
    pub how: How,
    /// How far from the seam the two melt together. Nothing at or below zero.
    #[serde(with = "raw::fx", default, skip_serializing_if = "sharp")]
    pub blend: Fx,
}

fn sharp(blend: &Fx) -> bool {
    *blend == Fx::ZERO
}

/// The smaller of two distances, lower near a tie by up to a quarter of `blend`, without a kink.
pub fn smooth_min(a: i64, b: i64, blend: i64) -> i64 {
    let near = (blend - (a - b).abs()).max(0);
    if near == 0 {
        return a.min(b);
    }
    a.min(b) - near * near / (4 * blend)
}

/// A distance and the material of the nearest part.
pub type Sample = (Fx, u8);

impl Join {
    /// A union takes the material of the nearer part. Of the others only an inlay brings
    /// its own.
    pub fn apply(self, first: Sample, second: Sample) -> Sample {
        let (a, b) = (i64::from(first.0.0), i64::from(second.0.0));
        let blend = i64::from(self.blend.0);
        let (d, material) = match self.how {
            How::Union if b < a => (smooth_min(a, b, blend), second.1),
            How::Union => (smooth_min(a, b, blend), first.1),
            How::Subtract => (-smooth_min(-a, b, blend), first.1),
            How::Intersect => (-smooth_min(-a, -b, blend), first.1),
            How::Inlay if b < 0 => (a, second.1),
            How::Inlay => (a, first.1),
        };
        (
            Fx(d.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32),
            material,
        )
    }
}
