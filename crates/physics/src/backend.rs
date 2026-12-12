use crate::config::{raw_fx, raw_pos, raw_vec};
use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct BackendId {
    pub name: String,
    pub revision: u32,
    pub numeric_profile: u32,
}

impl BackendId {
    pub fn new(name: impl Into<String>, revision: u32, numeric_profile: u32) -> Self {
        Self {
            name: name.into(),
            revision,
            numeric_profile,
        }
    }

    pub fn validate(&self) -> Result<(), PhysicsError> {
        if self.name.is_empty()
            || self.name.len() > 64
            || !self
                .name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err(PhysicsError::InvalidValue("backend name"));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhysicsConfig {
    pub tick_hz: u32,
    #[serde(with = "raw_pos")]
    pub origin: WorldPos,
    #[serde(with = "raw_vec")]
    pub gravity: Vec2Fx,
    pub limits: PhysicsLimits,
    pub solver: SolverSettings,
    pub sleep: SleepSettings,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhysicsLimits {
    #[serde(with = "raw_fx")]
    pub scene_extent: Fx,
    #[serde(with = "raw_fx")]
    pub max_motion: Fx,
    #[serde(with = "raw_fx")]
    pub max_query: Fx,
    #[serde(with = "raw_fx")]
    pub max_shape_extent: Fx,
    pub max_bodies: u32,
    pub max_colliders: u32,
    pub max_joints: u32,
    pub max_polygon_vertices: u32,
    pub max_tile_cells: u32,
    pub max_commands: u32,
    pub max_checkpoint_bytes: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SolverSettings {
    /// Velocity constraint passes per island and tick.
    pub iterations: u32,
    /// Position constraint passes per island and tick.
    pub position_iterations: u32,
    pub ccd_budget: u32,
    #[serde(with = "raw_fx")]
    pub contact_slop: Fx,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SleepSettings {
    #[serde(with = "raw_fx")]
    pub linear_threshold: Fx,
    #[serde(with = "raw_fx")]
    pub angular_threshold: Fx,
    pub consecutive_ticks: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PhysicsError {
    InvalidValue(&'static str),
    InvalidCommand(&'static str),
    MissingBody(BodyId),
    MissingCollider(ColliderId),
    MissingJoint(JointId),
    UnsupportedBackend(BackendId),
    DuplicateBackend(BackendId),
    LimitExceeded(&'static str),
    InvalidCheckpoint,
    IncompatibleCheckpoint,
}

impl fmt::Display for PhysicsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedBackend(id) => write!(
                f,
                "physics backend unavailable: {} revision {} profile {}",
                id.name, id.revision, id.numeric_profile
            ),
            _ => write!(f, "{self:?}"),
        }
    }
}

impl std::error::Error for PhysicsError {}

/// All reads observe the committed tick. A rejected step or restore leaves it intact.
pub trait PhysicsBackend: Send + Sync {
    fn id(&self) -> &BackendId;
    fn step(&mut self, commands: &[PhysicsCommand]) -> Result<TickResult, PhysicsError>;
    fn body(&self, id: BodyId) -> Option<BodyState>;
    /// The backend-independent topology when the backend keeps one. Checkpoint
    /// bytes stay the restore path; this exposes the shared shape for parity checks.
    fn topology(&self) -> Option<&CommandState> {
        None
    }
    fn raycast(
        &self,
        start: WorldPos,
        delta: Vec2Fx,
        filter: QueryFilter,
    ) -> Result<Option<Hit>, PhysicsError>;
    fn shape_cast(
        &self,
        shape: &ConvexShape,
        start: Pose,
        delta: Vec2Fx,
        filter: QueryFilter,
    ) -> Result<Option<Hit>, PhysicsError>;
    fn state_hash(&self) -> StateHash;
    fn snapshot(&self) -> Vec<u8>;
    fn restore(&mut self, snapshot: &[u8]) -> Result<(), PhysicsError>;
    /// A ray that also reports the segment it hit on an edge or chain. Backends without segments
    /// report no segment.
    fn raycast_feature(
        &self,
        start: WorldPos,
        delta: Vec2Fx,
        filter: QueryFilter,
    ) -> Result<Option<FeatureHit>, PhysicsError> {
        let hit = self.raycast(start, delta, filter)?;
        Ok(hit.map(|hit| FeatureHit { hit, segment: None }))
    }
    /// A shape cast that also reports the segment it hit on an edge or chain.
    fn shape_cast_feature(
        &self,
        shape: &ConvexShape,
        start: Pose,
        delta: Vec2Fx,
        filter: QueryFilter,
    ) -> Result<Option<FeatureHit>, PhysicsError> {
        let hit = self.shape_cast(shape, start, delta, filter)?;
        Ok(hit.map(|hit| FeatureHit { hit, segment: None }))
    }
    /// Whether a body is parked: kept in the checkpoint but out of the simulation.
    fn is_parked(&self, _id: BodyId) -> bool {
        false
    }
    /// Number of joint and contact warm rows currently held, for checkpoint parity checks.
    fn warm_row_counts(&self) -> (u32, u32) {
        (0, 0)
    }
    fn debug_draw(&self, flags: DebugFlags, sink: &mut dyn DebugSink);
}

/// Solver quality scenes a factory can execute with real motion and constraints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Capability {
    StackStability,
    JointLoad,
    CcdMotion,
    CharacterTraversal,
    TileContacts,
    /// Edge and chain contacts with ghost-vertex smoothing.
    EdgeContacts,
    /// Parking and unparking bodies.
    Parking,
}

pub trait PhysicsFactory: Send + Sync {
    /// Whether this factory runs the given quality scene with real motion. There is no default, so every
    /// backend states its capabilities and a production profile cannot skip the quality fixtures by omission.
    fn supports(&self, capability: Capability) -> bool;

    fn create(
        &self,
        id: &BackendId,
        config: &PhysicsConfig,
    ) -> Result<Box<dyn PhysicsBackend>, PhysicsError>;
}

/// An explicit set of profiles. Selection always uses the entire ID.
#[derive(Default)]
pub struct Registry<'a> {
    factories: BTreeMap<BackendId, &'a dyn PhysicsFactory>,
}

impl<'a> Registry<'a> {
    pub fn register(
        &mut self,
        id: BackendId,
        factory: &'a dyn PhysicsFactory,
    ) -> Result<(), PhysicsError> {
        id.validate()?;
        match self.factories.entry(id) {
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(factory);
                Ok(())
            }
            std::collections::btree_map::Entry::Occupied(entry) => {
                Err(PhysicsError::DuplicateBackend(entry.key().clone()))
            }
        }
    }

    pub fn find(&self, id: &BackendId) -> Result<&'a dyn PhysicsFactory, PhysicsError> {
        self.factories
            .get(id)
            .copied()
            .ok_or_else(|| PhysicsError::UnsupportedBackend(id.clone()))
    }

    pub fn create(
        &self,
        id: &BackendId,
        config: &PhysicsConfig,
    ) -> Result<Box<dyn PhysicsBackend>, PhysicsError> {
        let backend = self.find(id)?.create(id, &config.validate()?)?;
        if backend.id() != id {
            return Err(PhysicsError::UnsupportedBackend(id.clone()));
        }
        Ok(backend)
    }

    pub fn ids(&self) -> impl Iterator<Item = &BackendId> {
        self.factories.keys()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DebugKind {
    Shape = 0,
    Bounds,
    Contact,
    Joint,
    Sleeping,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DebugFlags(u8);

impl DebugFlags {
    pub const SHAPES: Self = Self::for_kind(DebugKind::Shape);
    pub const BOUNDS: Self = Self::for_kind(DebugKind::Bounds);
    pub const CONTACTS: Self = Self::for_kind(DebugKind::Contact);
    pub const JOINTS: Self = Self::for_kind(DebugKind::Joint);
    pub const SLEEPING: Self = Self::for_kind(DebugKind::Sleeping);
    pub const ALL: Self = Self(31);

    pub const fn for_kind(kind: DebugKind) -> Self {
        Self(1 << kind as u8)
    }

    pub const fn contains(self, flags: Self) -> bool {
        self.0 & flags.0 == flags.0
    }

    pub const fn union(self, flags: Self) -> Self {
        Self(self.0 | flags.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DebugSegment {
    pub start: WorldPos,
    pub end: WorldPos,
    pub kind: DebugKind,
}

pub trait DebugSink {
    fn segment(&mut self, segment: DebugSegment);
}
