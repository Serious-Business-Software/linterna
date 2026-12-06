//! Local and world transforms and the fixed-point trigonometry they use.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use serde::{Deserialize, Serialize};

/// One quarter turn in `Angle` units.
pub const QUARTER_TURN: u32 = 1 << 30;
/// `pi / 2` in Q16.16 raw units.
const HALF_PI: i64 = 102_944;

/// A local position: a world position for a root, or an offset from the parent for a child.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Position {
    /// An absolute world position, typically used by a root node.
    World(#[serde(with = "game::serde_pos")] WorldPos),
    /// An offset from the parent's world transform, or from the origin for a root.
    Offset(#[serde(with = "crate::serde_helpers::vec2")] Vec2Fx),
}

impl Default for Position {
    fn default() -> Self {
        Position::Offset(Vec2Fx::ZERO)
    }
}

/// The transform stored on one node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transform {
    /// Root world position or child-local offset.
    pub position: Position,
    /// Counterclockwise rotation in binary angle units.
    #[serde(with = "crate::serde_helpers::angle")]
    pub rotation: Angle,
    /// Per-axis scale, applied before the rotation.
    #[serde(with = "crate::serde_helpers::vec2")]
    pub scale: Vec2Fx,
}

impl Default for Transform {
    fn default() -> Self {
        Transform {
            position: Position::Offset(Vec2Fx::ZERO),
            rotation: Angle::ZERO,
            scale: Vec2Fx::new(Fx::ONE, Fx::ONE),
        }
    }
}

impl Transform {
    /// A root transform at an absolute position.
    pub fn at(position: WorldPos) -> Transform {
        Transform {
            position: Position::World(position),
            ..Transform::default()
        }
    }

    /// A transform at a parent-relative offset.
    pub fn offset(offset: Vec2Fx) -> Transform {
        Transform {
            position: Position::Offset(offset),
            ..Transform::default()
        }
    }

    /// Replaces the position.
    pub fn with_position(mut self, position: Position) -> Transform {
        self.position = position;
        self
    }

    /// Replaces the rotation.
    pub fn with_rotation(mut self, rotation: Angle) -> Transform {
        self.rotation = rotation;
        self
    }

    /// Replaces the per-axis scale.
    pub fn with_scale(mut self, scale: Vec2Fx) -> Transform {
        self.scale = scale;
        self
    }

    /// Sets the same scale on both axes.
    pub fn with_uniform_scale(mut self, scale: Fx) -> Transform {
        self.scale = Vec2Fx::new(scale, scale);
        self
    }

    /// Adds a parent-relative translation to this transform.
    pub fn translated(mut self, delta: Vec2Fx) -> Transform {
        self.position = match self.position {
            Position::Offset(v) => Position::Offset(v.add(delta)),
            Position::World(p) => Position::World(p.offset(delta)),
        };
        self
    }

    /// Adds a rotation to this transform.
    pub fn rotated(mut self, delta: Angle) -> Transform {
        self.rotation = self.rotation.wrapping_add(delta);
        self
    }

    /// Returns this transform's translation as a plain vector, with world chunks folded in.
    pub fn local_offset(self) -> Vec2Fx {
        match self.position {
            Position::Offset(v) => v,
            Position::World(p) => WorldPos::default().delta_to(p),
        }
    }
}

/// A fully composed transform in world space.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldTransform {
    /// The world position.
    #[serde(with = "game::serde_pos")]
    pub position: WorldPos,
    /// The accumulated counterclockwise rotation.
    #[serde(with = "crate::serde_helpers::angle")]
    pub rotation: Angle,
    /// The accumulated per-axis scale.
    #[serde(with = "crate::serde_helpers::vec2")]
    pub scale: Vec2Fx,
}

impl Default for WorldTransform {
    fn default() -> Self {
        WorldTransform::identity()
    }
}

impl WorldTransform {
    /// The origin, no rotation and unit scale.
    pub fn identity() -> WorldTransform {
        WorldTransform {
            position: WorldPos::default(),
            rotation: Angle::ZERO,
            scale: Vec2Fx::new(Fx::ONE, Fx::ONE),
        }
    }

    /// Composes a root local transform against the world origin.
    pub fn root(local: Transform) -> WorldTransform {
        let position = match local.position {
            Position::World(p) => p.rebase(),
            Position::Offset(v) => WorldPos::from_units(v.x, v.y),
        };
        WorldTransform {
            position,
            rotation: local.rotation,
            scale: local.scale,
        }
    }

    /// Composes a child local transform under this world transform.
    pub fn compose(self, local: Transform) -> WorldTransform {
        let offset = local.local_offset();
        let scaled = Vec2Fx::new(offset.x.mul(self.scale.x), offset.y.mul(self.scale.y));
        let (sin, cos) = sin_cos(self.rotation);
        WorldTransform {
            position: self.position.offset(rotate(scaled, sin, cos)),
            rotation: self.rotation.wrapping_add(local.rotation),
            scale: Vec2Fx::new(
                self.scale.x.mul(local.scale.x),
                self.scale.y.mul(local.scale.y),
            ),
        }
    }

    /// Maps a point expressed in this transform's local space to world space.
    pub fn point(self, local: Vec2Fx) -> WorldPos {
        let scaled = Vec2Fx::new(local.x.mul(self.scale.x), local.y.mul(self.scale.y));
        let (sin, cos) = sin_cos(self.rotation);
        self.position.offset(rotate(scaled, sin, cos))
    }

    /// Converts a world point into a parent-relative offset under this transform.
    pub fn inverse_point(self, world: WorldPos) -> Vec2Fx {
        let delta = self.position.delta_to(world);
        let (sin, cos) = sin_cos(self.rotation);
        let unrotated = rotate(delta, sin.neg(), cos);
        Vec2Fx::new(unrotated.x.div(self.scale.x), unrotated.y.div(self.scale.y))
    }

    /// Builds a local transform that would reproduce `world` under this parent.
    pub fn local_from_world(self, world: WorldTransform) -> Transform {
        Transform {
            position: Position::Offset(self.inverse_point(world.position)),
            rotation: world.rotation.wrapping_sub(self.rotation),
            scale: Vec2Fx::new(
                world.scale.x.div(self.scale.x),
                world.scale.y.div(self.scale.y),
            ),
        }
    }
}

/// Sine and cosine of an angle, in that order.
pub fn sin_cos(angle: Angle) -> (Fx, Fx) {
    (sin(angle), cos(angle))
}

/// Sine of an angle. Quarter turns are exact.
pub fn sin(angle: Angle) -> Fx {
    let rem = angle.bits() & (QUARTER_TURN - 1);
    match angle.bits() / QUARTER_TURN {
        0 => quarter_sin(rem),
        1 => quarter_sin(QUARTER_TURN - rem),
        2 => quarter_sin(rem).neg(),
        _ => quarter_sin(QUARTER_TURN - rem).neg(),
    }
}

/// Cosine of an angle. Quarter turns are exact.
pub fn cos(angle: Angle) -> Fx {
    let rem = angle.bits() & (QUARTER_TURN - 1);
    match angle.bits() / QUARTER_TURN {
        0 => quarter_sin(QUARTER_TURN - rem),
        1 => quarter_sin(rem).neg(),
        2 => quarter_sin(QUARTER_TURN - rem).neg(),
        _ => quarter_sin(rem),
    }
}

fn quarter_sin(rem: u32) -> Fx {
    if rem == 0 {
        return Fx::ZERO;
    }
    if rem == QUARTER_TURN {
        return Fx::ONE;
    }
    let x = (i64::from(rem) * HALF_PI) >> 30;
    let t = (x * x) >> 16;
    let t2 = (t * t) >> 16;
    let t3 = (t2 * t) >> 16;
    let t4 = (t3 * t) >> 16;
    let scale = i64::from(Fx::ONE.raw()) - t / 6 + t2 / 120 - t3 / 5040 + t4 / 362_880;
    Fx(((x * scale) >> 16) as i32)
}

/// Rotates a vector counterclockwise by its sine and cosine.
pub fn rotate(vector: Vec2Fx, sin: Fx, cos: Fx) -> Vec2Fx {
    Vec2Fx::new(
        vector.x.mul(cos).sub(vector.y.mul(sin)),
        vector.x.mul(sin).add(vector.y.mul(cos)),
    )
}
