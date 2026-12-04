//! Translation-only shape casts against static convex shapes.
//!
//! The cast advances by conservative bounds: at every step the exact clearance to the closest
//! feature cannot close faster than the full displacement speed, so the advance never passes a
//! contact. Time is reported in Q16.16 and quantized toward the start of the displacement.

use crate::collide::{closest_features, contact, cores_meet, dot_raw, length, radii, unit};
use crate::*;

/// The refinement budget of one cast. Each accepted step advances at least one time quantum, and
/// the clearance shrinks by a whole step, so real casts settle in a handful of steps.
const MAX_STEPS: usize = 64;

/// A shape cast result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CastHit {
    /// Fraction of the supplied displacement, quantized toward the start.
    pub toi: Fx,
    /// Outward normal of the target at impact. `None` reports an interior overlap at the start.
    pub normal: Option<Vec2Fx>,
}

/// Casts `moving` along `delta` against a static `target`.
///
/// Hits at the endpoint count, and a start that only touches the target counts when the
/// displacement moves into or along the surface. A start inside the target reports time zero
/// without a normal, and a zero displacement is an overlap test.
pub fn cast(moving: &Convex, target: &Convex, delta: Vec2Fx) -> Option<CastHit> {
    let reach = radii(moving, target);
    let speed = i64::from(delta.length_raw());
    let one = i64::from(Fx::ONE.0);
    let mut toi = 0i64;
    for _ in 0..MAX_STEPS {
        let moved = moving.translate(delta.scale(Fx(toi as i32)));
        let clearance;
        let normal;
        if cores_meet(moved.core(), target.core()) {
            let hit = contact(&moved, target)?;
            normal = hit.normal;
            if hit.depth > Fx::ZERO {
                return Some(CastHit {
                    toi: Fx(toi as i32),
                    normal: (toi > 0).then_some(normal),
                });
            }
            clearance = 0;
        } else {
            let (first, second, distance) = closest_features(moved.core(), target.core());
            normal = unit(first.sub(second));
            clearance = i64::from(length(distance) as i32) - reach;
        }
        if clearance < 0 {
            return Some(CastHit {
                toi: Fx(toi as i32),
                normal: (toi > 0).then_some(normal),
            });
        }
        if clearance == 0 {
            return (dot_raw(delta, normal) <= 0).then_some(CastHit {
                toi: Fx(toi as i32),
                normal: Some(normal),
            });
        }
        if speed == 0 || toi >= one {
            return None;
        }
        let step = (clearance << 16) / speed;
        if step == 0 {
            // The remaining gap is below one time quantum, which is the reported precision.
            return Some(CastHit {
                toi: Fx(toi as i32),
                normal: Some(normal),
            });
        }
        toi = (toi + step).min(one);
    }
    None
}
