//! Where in space new particles start, and which way that sends them.

use super::Dice;
use super::config::{not_negative, parse_vec};
use crate::particles::{invalid, parse_fx};
use crate::prelude::*;
use crate::{ConfigError, StateHasher};
use fixed::{Angle, Fx, Vec3Fx};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The space new particles start in, around the emitter. Every part of it is as likely as the next.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum EmitShape3d {
    #[default]
    Point,
    /// A ball, or only its surface with `shell`.
    Sphere {
        radius: String,
        #[serde(default)]
        shell: bool,
    },
    /// A box reaching `half` from the middle along each axis.
    Box { half: [String; 3] },
    /// A nozzle: a disc across the emitter's direction. Particles from its middle go straight and those from its
    /// edge lean out by `angle` degrees, up to 90.
    Cone { angle: String, radius: String },
    /// A flat disc across the emitter's direction. With `inner` above zero it is a ring.
    Disc {
        radius: String,
        #[serde(default = "zero")]
        inner: String,
    },
}

fn zero() -> String {
    "0".to_string()
}

/// A checked [`EmitShape3d`].
#[derive(Clone, Copy, Debug)]
pub(super) enum Place {
    Point,
    Sphere { radius: Fx, shell: bool },
    Box { half: Vec3Fx },
    Cone { angle: Angle, radius: Fx },
    Disc { radius: Fx, inner: Fx },
}

impl EmitShape3d {
    pub(super) fn place(&self) -> Result<Place, ConfigError> {
        let length = |text: &str| not_negative("shape", text);
        Ok(match self {
            EmitShape3d::Point => Place::Point,
            EmitShape3d::Sphere { radius, shell } => Place::Sphere {
                radius: length(radius)?,
                shell: *shell,
            },
            EmitShape3d::Box { half } => {
                let half = parse_vec("shape", half)?;
                if half.x.min(half.y).min(half.z) < Fx::ZERO {
                    return Err(invalid("shape", "must not be negative"));
                }
                Place::Box { half }
            }
            EmitShape3d::Cone { angle, radius } => {
                let angle = parse_fx("shape", angle)?;
                if !(Fx::ZERO..=Fx::from_int(90)).contains(&angle) {
                    return Err(invalid("shape", "a cone's angle must be from 0 through 90"));
                }
                Place::Cone {
                    angle: Angle::from_degrees_fx(angle),
                    radius: length(radius)?,
                }
            }
            EmitShape3d::Disc { radius, inner } => {
                let (radius, inner) = (length(radius)?, length(inner)?);
                if inner > radius {
                    return Err(invalid("shape", "a ring's inner radius is too large"));
                }
                Place::Disc { radius, inner }
            }
        })
    }
}

impl Place {
    /// Where a new particle starts, from the emitter, and the unit vector it heads along before `spread`: the
    /// emitter's `direction`, or away from the middle when `outward`.
    pub(super) fn start(&self, dice: Dice, direction: Vec3Fx, outward: bool) -> (Vec3Fx, Vec3Fx) {
        let roll = |nth: u32| dice.fraction(Dice::SHAPE + nth);
        let offset = match *self {
            Place::Point if outward => return (Vec3Fx::ZERO, dice.direction(Dice::SHAPE)),
            Place::Point => Vec3Fx::ZERO,
            Place::Sphere { radius, shell } => {
                let reach = if shell {
                    Fx::ONE
                } else {
                    dice.ball(Dice::SHAPE + 2)
                };
                dice.direction(Dice::SHAPE).scale_sat(radius.mul_sat(reach))
            }
            Place::Box { half } => {
                let side = |nth, half: Fx| roll(nth).add(roll(nth)).sub(Fx::ONE).mul_sat(half);
                Vec3Fx::new(side(0, half.x), side(1, half.y), side(2, half.z))
            }
            Place::Cone { angle, radius } => {
                let part = roll(0).sqrt();
                let out = dice.across(Dice::SHAPE + 1, direction);
                let lean = (u64::from(angle.0) * u64::from(part.0 as u32)) >> 16;
                let (sin, cos) = Angle(lean as u32).sin_cos();
                let heading = direction.scale(cos).add(out.scale(sin));
                return (out.scale_sat(radius.mul_sat(part)), heading);
            }
            Place::Disc { radius, inner } => {
                // The part of the way out, so that rings of the same area get the same number.
                let hole = if inner > Fx::ZERO {
                    inner.div_sat(radius)
                } else {
                    Fx::ZERO
                };
                let hole = hole.mul(hole);
                let part = hole.add(roll(0).mul(Fx::ONE.sub(hole))).sqrt();
                dice.across(Dice::SHAPE + 1, direction)
                    .scale_sat(radius.mul_sat(part))
            }
        };
        let heading = match offset {
            Vec3Fx::ZERO => direction,
            offset if outward => offset.normalize_or_zero(),
            _ => direction,
        };
        (offset, heading)
    }

    pub(super) fn hash(&self, h: &mut StateHasher) {
        let (kind, numbers) = match *self {
            Place::Point => (0, [Fx::ZERO; 3]),
            Place::Sphere { radius, shell } => (1 + u32::from(shell), [radius, Fx::ZERO, Fx::ZERO]),
            Place::Box { half } => (3, [half.x, half.y, half.z]),
            Place::Cone { angle, radius } => (4, [radius, Fx(angle.0 as i32), Fx::ZERO]),
            Place::Disc { radius, inner } => (5, [radius, inner, Fx::ZERO]),
        };
        h.write_u32(kind);
        h.write(&numbers);
    }
}
