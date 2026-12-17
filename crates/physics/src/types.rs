use crate::{Fx, Sidedness, TileCoord, TileRect, Vec2Fx, WorldPos};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BodyId(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ColliderId(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct JointId(pub u64);

/// One turn is the full unsigned range. Positive rotation is counterclockwise.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Angle(pub u32);

impl Angle {
    pub const fn wrapping_add(self, other: Self) -> Self {
        Self(self.0.wrapping_add(other.0))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pose {
    pub position: WorldPos,
    pub rotation: Angle,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LocalPose {
    pub offset: Vec2Fx,
    pub rotation: Angle,
}

/// World units and turns per second, with positive Y up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Velocity {
    pub linear: Vec2Fx,
    pub angular: Fx,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyKind {
    Dynamic {
        mass: Fx,
        inertia: Fx,
        ccd: bool,
        can_sleep: bool,
    },
    Kinematic,
    Static,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BodyDef {
    pub kind: BodyKind,
    pub pose: Pose,
    pub velocity: Velocity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BodyState {
    pub pose: Pose,
    pub velocity: Velocity,
    pub sleeping: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConvexShape {
    Circle {
        radius: Fx,
    },
    /// World-aligned axes and center offset even when the owner rotates.
    Aabb {
        half_extents: Vec2Fx,
    },
    Box {
        half_extents: Vec2Fx,
    },
    Polygon {
        vertices: Vec<Vec2Fx>,
    },
    Capsule {
        half_segment: Fx,
        radius: Fx,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColliderShape {
    Convex(ConvexShape),
    TileMap {
        bounds: TileRect,
        solid: Vec<TileCoord>,
    },
    Edge(EdgeShape),
    Chain(ChainShape),
}

/// The most points one chain may hold.
pub const MAX_CHAIN_POINTS: usize = 4096;

/// One segment from `a` to `b`, relative to the collider's local pose. Ghosts before `a` and after
/// `b` smooth seams and need `Sidedness::One`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EdgeShape {
    pub a: Vec2Fx,
    pub b: Vec2Fx,
    pub ghost: [Option<Vec2Fx>; 2],
    pub sided: Sidedness,
}

/// A sequence of segments through `points`, relative to the collider's local pose; a closed chain
/// wraps. An open chain's end ghosts come from `ghost`. Segment `i` reports as `first_segment + i`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChainShape {
    pub points: Arc<[Vec2Fx]>,
    pub closed: bool,
    pub ghost: [Option<Vec2Fx>; 2],
    pub sided: Sidedness,
    pub first_segment: u32,
}

/// The segment view of an edge or chain: points, closed, ghosts, sidedness and first segment.
pub(crate) type SegmentParts<'a> = (
    std::borrow::Cow<'a, [Vec2Fx]>,
    bool,
    [Option<Vec2Fx>; 2],
    Sidedness,
    u32,
);

impl ColliderShape {
    pub(crate) fn segment_parts(&self) -> Option<SegmentParts<'_>> {
        match self {
            ColliderShape::Edge(edge) => Some((
                vec![edge.a, edge.b].into(),
                false,
                edge.ghost,
                edge.sided,
                0,
            )),
            ColliderShape::Chain(chain) => Some((
                chain.points[..].into(),
                chain.closed,
                chain.ghost,
                chain.sided,
                chain.first_segment,
            )),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CollisionFilter {
    pub layers: u32,
    pub mask: u32,
}

impl CollisionFilter {
    pub const ALL: Self = Self {
        layers: u32::MAX,
        mask: u32::MAX,
    };

    pub const fn allows(self, other: Self) -> bool {
        self.layers & other.mask != 0 && other.layers & self.mask != 0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Material {
    pub friction: Fx,
    pub restitution: Fx,
}

impl Material {
    pub fn mix(self, other: Self) -> Self {
        Self {
            friction: self.friction.min(other.friction),
            restitution: self.restitution.max(other.restitution),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColliderKind {
    Solid,
    Sensor,
    OneWay { local_normal: Vec2Fx },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColliderDef {
    pub body: BodyId,
    pub local_pose: LocalPose,
    pub shape: ColliderShape,
    pub filter: CollisionFilter,
    pub material: Material,
    pub kind: ColliderKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JointDef {
    pub bodies: [BodyId; 2],
    pub anchors: [Vec2Fx; 2],
    pub collide_connected: bool,
    pub kind: JointKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JointKind {
    Distance {
        length: Fx,
    },
    Revolute,
    Prismatic {
        local_axis_a: Vec2Fx,
        reference_angle: Angle,
        travel: Option<[Fx; 2]>,
    },
    Weld {
        reference_angle: Angle,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileEdit {
    pub at: TileCoord,
    pub solid: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PhysicsCommand {
    InsertBody(BodyId, BodyDef),
    InsertCollider(ColliderId, ColliderDef),
    InsertJoint(JointId, JointDef),
    RemoveBody(BodyId),
    RemoveCollider(ColliderId),
    RemoveJoint(JointId),
    SetFilter(ColliderId, CollisionFilter),
    EditTiles(ColliderId, Vec<TileEdit>),
    SetVelocity(BodyId, Velocity),
    ApplyImpulse {
        body: BodyId,
        linear: Vec2Fx,
        angular: Fx,
    },
    SetKinematicTarget(BodyId, Pose),
    MoveCharacter(CharacterMove),
    /// Takes a kinematic or dynamic body out of the simulation, keeping its state exactly.
    Park(BodyId),
    /// Puts a parked body back exactly as parked.
    Unpark(BodyId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CharacterMove {
    pub collider: ColliderId,
    pub delta: Vec2Fx,
    pub skin: Fx,
    pub min_ground_dot: Fx,
    pub max_step_height: Fx,
    pub min_step_depth: Fx,
    pub snap_down: Fx,
    pub drop_through: Option<ColliderId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CharacterResult {
    pub collider: ColliderId,
    pub moved: Vec2Fx,
    pub ground: Option<GroundHit>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroundHit {
    pub collider: ColliderId,
    pub normal: Vec2Fx,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SensorEdge {
    Enter,
    Exit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SensorEvent {
    pub pair: [ColliderId; 2],
    pub edge: SensorEdge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContactEdge {
    Begin,
    End,
}

/// A solid solver contact between two colliders starting or stopping. The set of touching pairs is
/// the one the solver keeps for warm starting, so a resting contact begins once and ends once when
/// the colliders separate or one is removed. `pair` holds the two ascending collider IDs. A begin
/// carries the contact normal (unit, pointing from `pair[0]` toward `pair[1]`) and the first
/// contact point; an end carries neither.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContactEvent {
    pub pair: [ColliderId; 2],
    pub edge: ContactEdge,
    pub normal: Option<Vec2Fx>,
    pub point: Option<WorldPos>,
}

/// Work the fixed solver did on the committed tick. Rows are contact normal and tangent rows plus
/// joint constraint rows; a sleeping island contributes no solved rows. `pairs_tested` counts the
/// broad-phase candidate pairs (convex, tile cell and segment) the narrow phase examined.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SolverStats {
    pub awake_rows: u32,
    pub sleeping_rows: u32,
    pub solved_rows: u32,
    pub pairs_tested: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TickResult {
    pub tick: u64,
    pub sensors: Vec<SensorEvent>,
    /// Contact begin and end events, sorted by pair, then ends before begins.
    pub contacts: Vec<ContactEvent>,
    pub characters: Vec<CharacterResult>,
    pub ccd_clamped: Vec<BodyId>,
    pub solver: SolverStats,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueryFilter {
    pub collision: CollisionFilter,
    pub exclude_body: Option<BodyId>,
    pub include_sensors: bool,
    pub include_one_way: bool,
}

/// A query hit with the segment index it struck: `first_segment` plus the index inside the edge
/// (always 0) or chain, and `None` for other colliders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FeatureHit {
    pub hit: Hit,
    pub segment: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    /// Fraction of the supplied displacement in Q16.16.
    pub toi: Fx,
    pub collider: ColliderId,
    pub tile: Option<TileCoord>,
    pub normal: Option<Vec2Fx>,
}
