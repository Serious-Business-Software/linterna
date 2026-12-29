use field3d::Field3;
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::{Convex3, HeightField3, TriMesh3};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

pub(crate) mod serde_fx {
    use super::*;

    pub fn serialize<S: Serializer>(v: &Fx, s: S) -> Result<S::Ok, S::Error> {
        v.raw().serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Fx, D::Error> {
        Ok(Fx(i32::deserialize(d)?))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Physics3dError {
    InvalidTickRate,
    InvalidSolverIterations,
    InvalidSlop,
    InvalidMass,
    UnknownBody,
}

impl fmt::Display for Physics3dError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidTickRate => "tick_hz must be positive",
            Self::InvalidSolverIterations => "solver_iterations must be positive",
            Self::InvalidSlop => "contact_slop must be non-negative",
            Self::InvalidMass => "dynamic mass must be positive",
            Self::UnknownBody => "unknown body id",
        })
    }
}

impl std::error::Error for Physics3dError {}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct Body3dId(pub u64);

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct Collider3dId(pub u64);

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct Joint3dId(pub u64);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pose3 {
    #[serde(with = "game::serde_pos3")]
    pub position: WorldPos3,
    #[serde(with = "game::serde_quat")]
    pub rotation: QuatFx,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Velocity3 {
    #[serde(with = "game::serde_vec3")]
    pub linear: Vec3Fx,
    #[serde(with = "game::serde_vec3")]
    pub angular: Vec3Fx,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Physics3dConfig {
    pub tick_hz: u32,
    #[serde(with = "game::serde_pos3")]
    pub origin: WorldPos3,
    #[serde(with = "game::serde_vec3")]
    pub gravity: Vec3Fx,
    pub solver_iterations: u32,
    pub position_iterations: u32,
    #[serde(with = "serde_fx")]
    pub contact_slop: Fx,
    #[serde(with = "serde_fx")]
    pub sleep_linear: Fx,
    #[serde(with = "serde_fx")]
    pub sleep_angular: Fx,
    pub sleep_ticks: u32,
}

impl Physics3dConfig {
    pub fn standard(tick_hz: u32, origin: WorldPos3) -> Self {
        Self {
            tick_hz,
            origin: origin.rebase(),
            gravity: Vec3Fx::new(Fx::ZERO, Fx::ratio(-981, 100), Fx::ZERO),
            solver_iterations: 8,
            position_iterations: 3,
            contact_slop: Fx::ratio(1, 200),
            sleep_linear: Fx::ratio(1, 20),
            sleep_angular: Fx::ratio(1, 20),
            sleep_ticks: 30,
        }
    }

    pub fn validate(&self) -> Result<(), Physics3dError> {
        if self.tick_hz == 0 {
            return Err(Physics3dError::InvalidTickRate);
        }
        if self.solver_iterations == 0 {
            return Err(Physics3dError::InvalidSolverIterations);
        }
        if self.contact_slop < Fx::ZERO {
            return Err(Physics3dError::InvalidSlop);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BodyKind3d {
    Dynamic {
        #[serde(with = "serde_fx")]
        mass: Fx,
        ccd: bool,
        can_sleep: bool,
    },
    Kinematic,
    Static,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Body3dDef {
    pub kind: BodyKind3d,
    pub pose: Pose3,
    pub velocity: Velocity3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Body3dState {
    pub pose: Pose3,
    pub velocity: Velocity3,
    pub sleeping: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollisionFilter {
    pub layers: u32,
    pub mask: u32,
}

impl Default for CollisionFilter {
    fn default() -> Self {
        Self::ALL
    }
}

impl CollisionFilter {
    pub const ALL: Self = Self {
        layers: u32::MAX,
        mask: u32::MAX,
    };

    pub const fn allows(self, other: Self) -> bool {
        (self.layers & other.mask) != 0 && (other.layers & self.mask) != 0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColliderShape3d {
    Convex(Convex3),
    TriMesh(TriMesh3),
    HeightField(HeightField3),
    /// Ground that can be dug. It stands where its definition says, so its collider and its body have no pose of their
    /// own. [`Physics3dBackend::add_field`](crate::Physics3dBackend::add_field) makes both.
    Field(Field3),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Collider3dDef {
    pub body: Body3dId,
    #[serde(with = "game::serde_vec3")]
    pub local_pos: Vec3Fx,
    #[serde(with = "game::serde_quat")]
    pub local_rot: QuatFx,
    #[serde(with = "crate::serde_state::shape_serde")]
    pub shape: ColliderShape3d,
    pub filter: CollisionFilter,
    #[serde(with = "serde_fx")]
    pub friction: Fx,
    #[serde(with = "serde_fx")]
    pub restitution: Fx,
    pub is_sensor: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Physics3dEvent {
    SensorEntered {
        sensor: Collider3dId,
        other: Collider3dId,
    },
    SensorExited {
        sensor: Collider3dId,
        other: Collider3dId,
    },
    Contact {
        a: Collider3dId,
        b: Collider3dId,
        #[serde(with = "game::serde_vec3")]
        normal: Vec3Fx,
        #[serde(with = "serde_fx")]
        impulse: Fx,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorldRayHit3 {
    pub collider: Collider3dId,
    pub body: Body3dId,
    pub distance: Fx,
    pub point: WorldPos3,
    pub normal: Vec3Fx,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorldCastHit3 {
    pub collider: Collider3dId,
    pub body: Body3dId,
    pub fraction: Fx,
    pub point: WorldPos3,
    pub normal: Vec3Fx,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum JointKind3d {
    Ball,
    Hinge {
        #[serde(with = "game::serde_vec3")]
        axis: Vec3Fx,
        #[serde(with = "crate::serde_state::opt_angle2_serde")]
        limits: Option<[Angle; 2]>,
    },
    Slider {
        #[serde(with = "game::serde_vec3")]
        axis: Vec3Fx,
        #[serde(with = "crate::serde_state::opt_fx2_serde")]
        limits: Option<[Fx; 2]>,
    },
    Fixed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Joint3dDef {
    pub body_a: Body3dId,
    pub body_b: Body3dId,
    #[serde(with = "game::serde_vec3")]
    pub anchor_a: Vec3Fx,
    #[serde(with = "game::serde_vec3")]
    pub anchor_b: Vec3Fx,
    pub kind: JointKind3d,
}
