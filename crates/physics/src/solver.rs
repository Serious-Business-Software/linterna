//! The fixed-point rigid-body solver. Fallible batches are staged on a clone.
//! Proven collision-free ticks check overflow before committing positions.
mod flight;
mod support;

use crate::*;
use std::collections::{BTreeMap, BTreeSet};

#[doc(hidden)]
pub mod solver_codec;

const SOLVER_MAGIC: [u8; 4] = *b"LNFS";
const SOLVER_VERSION: u32 = 3;

/// A body's solver state: one `LNFX` row, so the extended payload needs no conversion.
use solver_codec::BodyRow as FixedBody;
/// Warm-start rows are keyed by `LNFX`'s features; `LNFS` holds points and tiles only.
use solver_codec::Feature as ContactFeature;
use solver_codec::JointWarm;

impl FixedBody {
    fn below_sleep_thresholds(&self, sleep: &SleepSettings) -> bool {
        // Validated thresholds are nonnegative.
        self.velocity.linear.length_raw() <= sleep.linear_threshold.raw() as u32
            && self.velocity.angular.raw().abs() <= sleep.angular_threshold.raw()
    }

    fn new(def: &BodyDef) -> Self {
        Self {
            pose: def.pose,
            velocity: def.velocity,
            sleeping: false,
            still: 0,
            parked: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ContactImpulse {
    normal: Fx,
    tangent: Fx,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct ContactKey {
    first: ColliderId,
    second: ColliderId,
    feature: ContactFeature,
}

#[derive(Clone, Debug)]
struct ManifoldPoint {
    key: ContactKey,
    point: Vec2Fx,
    depth: Fx,
    normal_impulse: Fx,
    tangent_impulse: Fx,
    bias: Fx,
}

#[derive(Clone, Debug)]
struct Manifold {
    a: BodyId,
    b: BodyId,
    normal: Vec2Fx,
    friction: Fx,
    restitution: Fx,
    points: Vec<ManifoldPoint>,
}

/// Parked bodies' solver state, held out of one tick's solve.
struct Aside {
    bodies: BTreeMap<BodyId, FixedBody>,
    joints: BTreeMap<JointId, JointWarm>,
    contacts: BTreeMap<ContactKey, ContactImpulse>,
}

type DecodedState = (
    CommandState,
    BTreeMap<BodyId, FixedBody>,
    BTreeMap<JointId, JointWarm>,
    BTreeMap<ContactKey, ContactImpulse>,
);

/// A placed convex collider: owner, shape, kind, filter and material.
type PlacedConvex = (BodyId, Convex, ColliderKind, CollisionFilter, Material);

// Static poses cannot change during advance_positions. Cache placement
// only after pair filtering, and discard it before the next step.
struct RotationTarget<'a> {
    id: ColliderId,
    def: &'a ColliderDef,
    placed: Option<Convex>,
}

// Kinematic poses and velocities are fixed for this position pass.
struct ShoveTarget<'a> {
    id: ColliderId,
    def: &'a ColliderDef,
    direction: Vec2Fx,
    placed: Option<Convex>,
}

struct TileContacts {
    a: BodyId,
    b: BodyId,
    friction: Fx,
    restitution: Fx,
    normals: BTreeMap<(i32, i32), TileNormalPoints>,
}

struct TileNormalPoints {
    normal: Vec2Fx,
    points: Vec<crate::collide::ContactPoint>,
    tiles: Vec<TileCoord>,
}

/// The newest `fixed` revision. Revision 2 holds CCD bodies past `ccd_budget` at their last safe
/// pose and reports them (fixed rule 5), and treats `Velocity::angular` as turns per second in the
/// contact and joint solve, as the integrator does.
pub const FIXED_REVISION_LATEST: u32 = 2;

/// The canonical fixed-point profile at revision 1, the behavior existing replays, checkpoints and
/// frozen hashes were recorded with. New worlds should prefer [`fixed_backend_id_latest`].
pub fn fixed_backend_id() -> BackendId {
    BackendId::new("fixed", 1, 1)
}

/// The canonical fixed-point profile at [`FIXED_REVISION_LATEST`].
pub fn fixed_backend_id_latest() -> BackendId {
    BackendId::new("fixed", FIXED_REVISION_LATEST, 1)
}

#[derive(Clone, Debug)]
pub struct FixedFactory {
    id: BackendId,
}

impl Default for FixedFactory {
    fn default() -> Self {
        Self {
            id: fixed_backend_id(),
        }
    }
}

impl FixedFactory {
    pub fn new(id: BackendId) -> Self {
        Self { id }
    }
    pub fn id(&self) -> &BackendId {
        &self.id
    }
}

impl PhysicsFactory for FixedFactory {
    fn supports(&self, capability: Capability) -> bool {
        matches!(
            capability,
            Capability::StackStability
                | Capability::JointLoad
                | Capability::CcdMotion
                | Capability::TileContacts
                | Capability::Parking
                | Capability::EdgeContacts
        )
    }

    fn create(
        &self,
        id: &BackendId,
        config: &PhysicsConfig,
    ) -> Result<Box<dyn PhysicsBackend>, PhysicsError> {
        // One factory serves every revision of its name and numeric profile. The world branches on
        // its revision, so an old replay keeps the behavior it was recorded with.
        let same_profile = id.name == self.id.name && id.numeric_profile == self.id.numeric_profile;
        if id != &self.id && !(same_profile && (1..=FIXED_REVISION_LATEST).contains(&id.revision)) {
            return Err(PhysicsError::UnsupportedBackend(id.clone()));
        }
        Ok(Box::new(FixedWorld::new(id.clone(), config.validate()?)))
    }
}

#[derive(Default)]
struct QueryBounds(std::sync::OnceLock<Vec<QueryEntry>>);

struct QueryEntry {
    id: ColliderId,
    bounds: Option<(Vec2Fx, Vec2Fx)>,
}

// Steps stage a clone and restores construct a new world. Neither may inherit old poses.
impl Clone for QueryBounds {
    fn clone(&self) -> Self {
        Self::default()
    }
}

#[derive(Clone)]
pub struct FixedWorld {
    id: BackendId,
    config: PhysicsConfig,
    topology: CommandState,
    bodies: BTreeMap<BodyId, FixedBody>,
    joint_warm: BTreeMap<JointId, JointWarm>,
    contact_warm: BTreeMap<ContactKey, ContactImpulse>,
    stats: SolverStats,
    queries: QueryBounds,
    // Remaining ticks for linear motion, or raw travel budget under gravity.
    flight: u32,
    // Scratch proof. Never serialized, never inherited by a staged step.
    equilibrium: bool,
    /// The last solve's normal (from the lower collider ID's body toward the other) and first
    /// point per touching pair, for contact begin events. Scratch: never hashed or checkpointed.
    touched: BTreeMap<(ColliderId, ColliderId), (Vec2Fx, Vec2Fx)>,
}

impl FixedWorld {
    fn new(id: BackendId, config: PhysicsConfig) -> Self {
        Self {
            id,
            config,
            topology: CommandState::default(),
            bodies: BTreeMap::new(),
            joint_warm: BTreeMap::new(),
            contact_warm: BTreeMap::new(),
            stats: SolverStats::default(),
            queries: QueryBounds::default(),
            flight: 0,
            equilibrium: false,
            touched: BTreeMap::new(),
        }
    }

    /// Whether this world runs at `revision` or later. Each revision's fixes apply from it on.
    fn at_least(&self, revision: u32) -> bool {
        self.id.revision >= revision
    }

    /// Removing a keyed, edge or chain collider wakes every body whose island touched it in the
    /// previous tick, so an unloaded chunk or a cut drops a sleeping stack. Other removals keep
    /// today's behavior.
    fn wake_on_keyed_removal(&mut self, before: &CommandState, commands: &[PhysicsCommand]) {
        // Only a prior contact can seed the wake traversal. Without one,
        // even a removed keyed collider cannot wake a joint neighbour.
        if self.contact_warm.is_empty() || commands.is_empty() {
            return;
        }
        let mut removed = BTreeSet::new();
        for command in commands {
            match command {
                PhysicsCommand::RemoveCollider(id) => removed.extend([*id]),
                PhysicsCommand::RemoveBody(body) => removed.extend(
                    (before.colliders.iter())
                        .filter(|(_, def)| def.body == *body)
                        .map(|(&id, _)| id),
                ),
                _ => {}
            }
        }
        removed.retain(|id| {
            keyed::is_keyed(id.0)
                || (before.collider(*id)).is_some_and(|def| def.shape.segment_parts().is_some())
        });
        if removed.is_empty() {
            return;
        }
        let owner = |id: &ColliderId| before.collider(*id).map(|def| def.body);
        let mut links: BTreeMap<BodyId, Vec<BodyId>> = BTreeMap::new();
        let mut pending = Vec::new();
        for key in self.contact_warm.keys() {
            let (Some(a), Some(b)) = (owner(&key.first), owner(&key.second)) else {
                continue;
            };
            pending.extend(removed.contains(&key.first).then_some(b));
            pending.extend(removed.contains(&key.second).then_some(a));
            links.entry(a).or_default().push(b);
            links.entry(b).or_default().push(a);
        }
        for joint in before.joints.values() {
            let [a, b] = joint.bodies;
            links.entry(a).or_default().push(b);
            links.entry(b).or_default().push(a);
        }
        let dynamic = |id: &BodyId| {
            matches!(
                before.body(*id).map(|def| def.kind),
                Some(BodyKind::Dynamic { .. })
            )
        };
        let mut seen = BTreeSet::new();
        while let Some(id) = pending.pop() {
            if !dynamic(&id) || !seen.insert(id) {
                continue;
            }
            if let Some(body) = self.bodies.get_mut(&id) {
                body.sleeping = false;
                body.still = 0;
            }
            pending.extend(links.get(&id).into_iter().flatten().copied());
        }
    }

    /// Takes parked bodies out of the solve (fixed rule 12): their rows, colliders, joints and warm
    /// rows wait aside, so no contact, joint, integration or wake (keyed removal, `EditTiles`)
    /// reaches them, and [`Self::bring_back`] returns them untouched.
    fn set_aside(&mut self) -> Aside {
        let parked = self.topology.parked.clone();
        let on_parked = |def: &ColliderDef| parked.contains(&def.body);
        let colliders: BTreeSet<ColliderId> = (self.topology.colliders.iter())
            .filter(|(_, def)| on_parked(def))
            .map(|(&id, _)| id)
            .collect();
        let topology = &mut self.topology;
        topology.colliders.retain(|id, _| !colliders.contains(id));
        topology.bodies.retain(|id, _| !parked.contains(id));
        let joints = take_where(&mut topology.joints, |_, joint| {
            joint.bodies.iter().any(|body| parked.contains(body))
        });
        Aside {
            bodies: take_where(&mut self.bodies, |id, _| parked.contains(id)),
            joints: take_where(&mut self.joint_warm, |id, _| joints.contains_key(id)),
            contacts: take_where(&mut self.contact_warm, |key, _| {
                colliders.contains(&key.first) || colliders.contains(&key.second)
            }),
        }
    }

    /// Returns parked state after the solve, dropping warm rows whose joint or other collider the
    /// batch removed, and marks every body row with its parked flag.
    fn bring_back(&mut self, aside: Aside) {
        let topology = &self.topology;
        self.bodies.extend(aside.bodies);
        let joints = aside.joints.into_iter();
        (self.joint_warm).extend(joints.filter(|(id, _)| topology.joints.contains_key(id)));
        let contacts = aside.contacts.into_iter().filter(|(key, _)| {
            topology.colliders.contains_key(&key.first)
                && topology.colliders.contains_key(&key.second)
        });
        self.contact_warm.extend(contacts);
        for (id, body) in &mut self.bodies {
            body.parked = topology.is_parked(*id);
        }
    }

    // The staged topology is final. An ID present at both boundaries
    // keeps its row even if a keyed body was removed and reinserted.
    fn sync_bodies(&mut self, commands: &[PhysicsCommand]) {
        for command in commands {
            match command {
                PhysicsCommand::RemoveBody(id) if !self.topology.bodies.contains_key(id) => {
                    self.bodies.remove(id);
                }
                PhysicsCommand::InsertBody(id, _) => {
                    if let Some(def) = self.topology.body(*id) {
                        self.bodies
                            .entry(*id)
                            .or_insert_with(|| FixedBody::new(def));
                    }
                }
                _ => {}
            }
        }
    }

    fn apply_commands(
        &mut self,
        commands: &[PhysicsCommand],
    ) -> Result<BTreeSet<BodyId>, PhysicsError> {
        let mut moving = BTreeSet::new();
        for command in commands {
            match command {
                PhysicsCommand::SetVelocity(id, velocity) => {
                    if let Some(body) = self.bodies.get_mut(id) {
                        body.velocity = *velocity;
                        body.sleeping = false;
                        body.still = 0;
                    }
                }
                PhysicsCommand::ApplyImpulse {
                    body: id,
                    linear,
                    angular,
                } => {
                    if let (Some(body), Some(def)) =
                        (self.bodies.get_mut(id), self.topology.body(*id))
                        && let BodyKind::Dynamic { mass, inertia, .. } = def.kind
                    {
                        let quotient = |value: Fx, divisor: Fx| -> Result<Fx, PhysicsError> {
                            let wide = i64::from(value.raw()) * i64::from(Fx::ONE.raw())
                                / i64::from(divisor.raw());
                            i32::try_from(wide)
                                .map(Fx)
                                .map_err(|_| PhysicsError::LimitExceeded("impulse velocity"))
                        };
                        let add = |base: Fx, delta: Fx| -> Result<Fx, PhysicsError> {
                            i32::try_from(i64::from(base.raw()) + i64::from(delta.raw()))
                                .map(Fx)
                                .map_err(|_| PhysicsError::LimitExceeded("impulse velocity"))
                        };
                        body.velocity.linear = Vec2Fx::new(
                            add(body.velocity.linear.x, quotient(linear.x, mass)?)?,
                            add(body.velocity.linear.y, quotient(linear.y, mass)?)?,
                        );
                        body.velocity.angular =
                            add(body.velocity.angular, quotient(*angular, inertia)?)?;
                        body.sleeping = false;
                        body.still = 0;
                    }
                }
                PhysicsCommand::SetKinematicTarget(id, target) => {
                    if let Some(body) = self.bodies.get_mut(id) {
                        let start =
                            relative_vec(&self.config, body.pose.position).unwrap_or_default();
                        let end = relative_vec(&self.config, target.position).unwrap_or_default();
                        // A validated profile keeps tick_hz in 1..=1000, inside i32.
                        body.velocity.linear = end
                            .sub(start)
                            .scale(Fx::from_int(self.config.tick_hz as i32));
                        body.pose = *target;
                        moving.insert(*id);
                    }
                }
                PhysicsCommand::InsertCollider(_, def) => {
                    if let Some(body) = self.bodies.get_mut(&def.body) {
                        body.sleeping = false;
                        body.still = 0;
                    }
                }
                PhysicsCommand::SetFilter(id, _) => {
                    if let Some(def) = self.topology.collider(*id)
                        && let Some(body) = self.bodies.get_mut(&def.body)
                    {
                        body.sleeping = false;
                        body.still = 0;
                    }
                }
                PhysicsCommand::EditTiles(id, _) => {
                    if let Some(def) = self.topology.collider(*id)
                        && let Some(body) = self.bodies.get_mut(&def.body)
                    {
                        body.sleeping = false;
                        body.still = 0;
                    }
                    // An edited cell can remove the support under any sleeping island.
                    let dynamic: Vec<BodyId> = self
                        .bodies
                        .keys()
                        .copied()
                        .filter(|body| self.is_dynamic(*body))
                        .collect();
                    for body_id in dynamic {
                        if let Some(body) = self.bodies.get_mut(&body_id) {
                            body.sleeping = false;
                            body.still = 0;
                        }
                    }
                }
                _ => (),
            }
        }
        Ok(moving)
    }

    fn integrate_velocities(&mut self, moving: &BTreeSet<BodyId>) -> Result<(), PhysicsError> {
        // A validated profile keeps tick_hz in 1..=1000, inside i32.
        let dt = Fx::ONE.div(Fx::from_int(self.config.tick_hz as i32));
        for (&id, body) in &mut self.bodies {
            let kind = self.topology.body(id).map(|def| def.kind);
            match kind {
                Some(BodyKind::Dynamic { .. }) if !body.sleeping => {
                    body.velocity.linear = body.velocity.linear.add(self.config.gravity.scale(dt));
                }
                Some(BodyKind::Kinematic) if !moving.contains(&id) => {
                    body.velocity = Velocity::default();
                }
                Some(BodyKind::Static) => body.velocity = Velocity::default(),
                _ => (),
            }
        }
        Ok(())
    }

    fn advance_positions(
        &mut self,
        moving: &BTreeSet<BodyId>,
    ) -> Result<Vec<BodyId>, PhysicsError> {
        let dt = Fx::ONE.div(Fx::from_int(self.config.tick_hz as i32));
        // Snapshot intended translations before clamping changes velocities.
        // BTreeMap traversal already gives the sorted order needed by CCD.
        let deltas: Vec<_> = self
            .bodies
            .iter()
            .filter_map(|(&id, body)| {
                if body.sleeping {
                    return None;
                }
                let BodyKind::Dynamic { ccd, .. } = self.topology.body(id)?.kind else {
                    return None;
                };
                Some((id, body.velocity.linear.scale(dt), ccd))
            })
            .collect();
        let disabled = self.disabled_contact_pairs();
        let mut clamped = BTreeSet::new();
        let mut ccd_bodies = 0;
        let mut skip_translation = None;
        let mut convoy_targets = None;
        let mut rotation_targets = None;
        let mut shove_targets = None;
        // Every cast sees the same static maps in collider ID order.
        // Keep the common zero- and one-map cases on the stack.
        let mut first = None;
        let mut multiple = Vec::new();
        for (&id, def) in &self.topology.colliders {
            if !matches!(def.shape, ColliderShape::TileMap { .. })
                || matches!(def.kind, ColliderKind::Sensor)
                || !matches!(
                    self.topology.body(def.body).map(|b| b.kind),
                    Some(BodyKind::Static)
                )
            {
                continue;
            }
            if let Some(initial) = first {
                if multiple.is_empty() {
                    multiple.push(initial);
                }
                multiple.push((id, def));
            } else {
                first = Some((id, def));
            }
        }
        let tile_walls = if multiple.is_empty() {
            first.as_slice()
        } else {
            &multiple
        };
        // Deltas are in body order. Check collider ordering only if a
        // cast needs an owner lookup, then share the cursor across casts.
        let mut ordered = None;
        let mut owners = self.topology.colliders.iter().peekable();
        for &(id, mut delta, ccd) in &deltas {
            let body = self.bodies.get(&id).ok_or(PhysicsError::MissingBody(id))?;
            let (pose, velocity) = (body.pose, body.velocity);
            let mut walls = Vec::new();
            let mut rotation = next_rotation(pose.rotation, velocity.angular, self.config.tick_hz);
            // From revision 2 a CCD body that neither moves nor turns spends no budget, and a moving
            // one past the budget is held at its start pose, its last known safe pose, and reported
            // (fixed rule 5). Revision 1 moved it unswept and unreported.
            let free = self.at_least(2) && delta == Vec2Fx::ZERO && rotation == pose.rotation;
            let mut sweep = ccd && free;
            if ccd && !free {
                if ccd_bodies < self.config.solver.ccd_budget {
                    ccd_bodies += 1;
                    sweep = true;
                } else if self.at_least(2) {
                    delta = Vec2Fx::ZERO;
                    rotation = pose.rotation;
                    clamped.insert(id);
                }
            }
            let mut owner_shapes = || {
                let sorted = *ordered.get_or_insert_with(|| {
                    self.topology
                        .colliders
                        .values()
                        .map(|def| def.body)
                        .is_sorted()
                });
                if sorted {
                    while owners.next_if(|(_, def)| def.body < id).is_some() {}
                }
                // A cloned cursor can be replayed for each slide or platform.
                // With shuffled owners the caller filters the complete scan.
                owners
                    .clone()
                    .take_while(move |(_, def)| !sorted || def.body == id)
            };
            if sweep {
                // A translation hit requires a strictly closing dot product.
                // Check once, lazily, against the same intended deltas as the
                // cast. Missing entries (static, sleeping or kinematic) must
                // still be treated as stationary targets.
                if delta != Vec2Fx::ZERO
                    && !*skip_translation.get_or_insert_with(|| {
                        (deltas.len() == self.bodies.len() && deltas.iter().all(|d| d.1 == delta))
                            || self.clear_translations(&deltas).is_some()
                    })
                {
                    // If all awake movers share one translation, only bodies
                    // outside the snapshot have relative motion. Keep their
                    // original collider order for equal-time hits.
                    let targets = convoy_targets.get_or_insert_with(|| {
                        (deltas.len() >= 8 && deltas.iter().all(|d| d.1 == delta)).then(|| {
                            self.topology
                                .colliders
                                .iter()
                                .filter(|(_, def)| {
                                    deltas.binary_search_by_key(&def.body, |d| d.0).is_err()
                                })
                                .collect::<Vec<_>>()
                        })
                    });
                    let (limited, convex_walls) = self.clamp_convex_motion(
                        id,
                        delta,
                        &deltas,
                        &disabled,
                        targets.as_deref(),
                        owner_shapes(),
                    )?;
                    if limited != delta {
                        clamped.insert(id);
                    }
                    delta = limited;
                    walls.extend(convex_walls);
                }
                // Static membership is fixed throughout this pass. Build
                // the target list lazily in the original collider order.
                if rotation != pose.rotation {
                    let topology = &self.topology;
                    let targets = rotation_targets.get_or_insert_with(|| {
                        if deltas.len() == self.bodies.len() {
                            return Vec::new();
                        }
                        let targets = topology
                            .colliders
                            .iter()
                            .filter(|(_, def)| {
                                matches!(
                                    topology.body(def.body).map(|b| b.kind),
                                    Some(BodyKind::Static)
                                )
                            })
                            .map(|(&id, def)| RotationTarget {
                                id,
                                def,
                                placed: None,
                            })
                            .collect::<Vec<_>>();
                        if !targets.is_empty()
                            && deltas.len() >= 8
                            && self.clear_rotations().is_some()
                        {
                            return Vec::new();
                        }
                        targets
                    });
                    if !targets.is_empty()
                        && let Some(limited) = self.clamp_rotation(
                            id,
                            pose,
                            rotation,
                            &disabled,
                            targets,
                            owner_shapes(),
                        )?
                    {
                        if limited != rotation {
                            clamped.insert(id);
                        }
                        rotation = limited;
                    }
                }
                // integrate_velocities zeros every kinematic velocity except
                // this tick's targets. A stationary platform cannot shove.
                if !moving.is_empty() {
                    let targets = shove_targets.get_or_insert_with(|| {
                        self.topology
                            .colliders
                            .iter()
                            .filter_map(|(&id, def)| {
                                if !moving.contains(&def.body)
                                    || !matches!(def.shape, ColliderShape::Convex(_))
                                    || !matches!(
                                        self.topology.body(def.body)?.kind,
                                        BodyKind::Kinematic
                                    )
                                {
                                    return None;
                                }
                                let direction = self
                                    .bodies
                                    .get(&def.body)?
                                    .velocity
                                    .linear
                                    .normalize_or_zero();
                                (direction != Vec2Fx::ZERO).then_some(ShoveTarget {
                                    id,
                                    def,
                                    direction,
                                    placed: None,
                                })
                            })
                            .collect::<Vec<_>>()
                    });
                    let candidates = owner_shapes();
                    let shoved = self.kinematic_shove(id, delta, &disabled, targets, candidates)?;
                    if shoved != delta {
                        clamped.insert(id);
                    }
                    delta = shoved;
                }
            }
            if !tile_walls.is_empty() {
                let candidates = owner_shapes();
                let (limited, tile_walls) =
                    self.clamp_tile_motion(id, delta, tile_walls, candidates)?;
                if limited != delta {
                    clamped.insert(id);
                }
                delta = limited;
                walls.extend(tile_walls);
            }
            let next = advance(&self.config, pose, delta, rotation)?;
            let body = self
                .bodies
                .get_mut(&id)
                .ok_or(PhysicsError::MissingBody(id))?;
            body.pose = next;
            // The clamp leaves the body touching the wall at zero depth, which makes no contact. Without this, the
            // next tick starts touching with the same closing speed, the cast skips the touching hit, and the body
            // passes through. Remove the speed into the wall, or reflect it by the pair's restitution.
            for (normal, restitution) in walls {
                let into = Fx((crate::collide::dot_raw(body.velocity.linear, normal) >> 16) as i32);
                if into < Fx::ZERO {
                    let change = into.mul(Fx::ONE.add(restitution));
                    body.velocity.linear = body.velocity.linear.sub(normal.scale(change));
                }
            }
        }
        Ok(clamped.into_iter().collect())
    }

    /// Shortens a CCD body's translation to the first static convex or moving convex target it would cross.
    ///
    /// The target's own intended translation is subtracted from the relative motion, so two approaching
    /// bodies each keep the same time of impact. A body already touching a target and moving into it keeps
    /// only the sliding part and casts again, up to three times for a corner.
    fn clamp_convex_motion<'a>(
        &self,
        id: BodyId,
        delta: Vec2Fx,
        deltas: &[(BodyId, Vec2Fx, bool)],
        disabled: &BTreeSet<(BodyId, BodyId)>,
        targets: Option<&[(&ColliderId, &ColliderDef)]>,
        candidates: impl Iterator<Item = (&'a ColliderId, &'a ColliderDef)> + Clone,
    ) -> Result<(Vec2Fx, Vec<(Vec2Fx, Fx)>), PhysicsError> {
        let initial = delta;
        let mut delta = delta;
        let mut walls = Vec::new();
        for _ in 0..3 {
            if delta == Vec2Fx::ZERO {
                break;
            }
            // Sliding changes relative motion, so subsequent casts must
            // consider the other movers again.
            let hit = if let Some(targets) = targets.filter(|_| delta == initial) {
                self.convex_hit_in(id, delta, &[], disabled, Some(targets), candidates.clone())?
            } else {
                self.convex_hit_in(id, delta, deltas, disabled, None, candidates.clone())?
            };
            let Some((toi, normal, restitution, target_delta)) = hit else {
                break;
            };
            if toi > Fx::ZERO {
                walls.push((normal, restitution));
                return Ok((delta.scale(toi), walls));
            }
            let own_into = Fx((crate::collide::dot_raw(delta, normal) >> 16) as i32);
            let relative_into =
                Fx((crate::collide::dot_raw(delta.sub(target_delta), normal) >> 16) as i32);
            if relative_into < Fx::ZERO && own_into < Fx::ZERO {
                delta = delta.sub(normal.scale(own_into));
                walls.push((normal, Fx::ZERO));
                continue;
            }
            break;
        }
        Ok((delta, walls))
    }

    /// The earliest convex hit over the relative motion, with its target's intended translation.
    #[cfg(test)]
    fn first_convex_hit(
        &self,
        id: BodyId,
        delta: Vec2Fx,
        deltas: &[(BodyId, Vec2Fx, bool)],
        disabled: &BTreeSet<(BodyId, BodyId)>,
    ) -> Result<Option<(Fx, Vec2Fx, Fx, Vec2Fx)>, PhysicsError> {
        self.convex_hit_in(
            id,
            delta,
            deltas,
            disabled,
            None,
            self.topology.colliders.iter(),
        )
    }

    fn convex_hit_in<'a>(
        &self,
        id: BodyId,
        delta: Vec2Fx,
        deltas: &[(BodyId, Vec2Fx, bool)],
        disabled: &BTreeSet<(BodyId, BodyId)>,
        targets: Option<&[(&ColliderId, &ColliderDef)]>,
        candidates: impl Iterator<Item = (&'a ColliderId, &'a ColliderDef)>,
    ) -> Result<Option<(Fx, Vec2Fx, Fx, Vec2Fx)>, PhysicsError> {
        let owner = self.bodies.get(&id).ok_or(PhysicsError::MissingBody(id))?;
        let mut best: Option<(Fx, Vec2Fx, Fx, Vec2Fx)> = None;
        for (&collider, def) in candidates {
            if def.body != id {
                continue;
            }
            let ColliderShape::Convex(shape) = &def.shape else {
                continue;
            };
            if matches!(def.kind, ColliderKind::Sensor) {
                continue;
            }
            let position = relative_vec(&self.config, owner.pose.position)?;
            let moving = place_shape(shape, position, owner.pose.rotation, def.local_pose);
            let view = ColliderView {
                id: collider,
                body: id,
                filter: def.filter,
                kind: def.kind,
            };
            let mut all = self.topology.colliders.iter();
            let mut selected = targets.unwrap_or_default().iter().copied();
            while let Some((&target_id, target_def)) = if targets.is_some() {
                selected.next()
            } else {
                all.next()
            } {
                if target_def.body == id || disabled.contains(&ordered_pair(id, target_def.body)) {
                    continue;
                }
                if matches!(target_def.shape, ColliderShape::TileMap { .. }) {
                    continue;
                }
                let target_view = ColliderView {
                    id: target_id,
                    body: target_def.body,
                    filter: target_def.filter,
                    kind: target_def.kind,
                };
                if !solid_pair(view, target_view) {
                    continue;
                }
                let target_delta = deltas
                    .binary_search_by_key(&target_def.body, |entry| entry.0)
                    .map_or(Vec2Fx::ZERO, |index| deltas[index].1);
                let relative_delta = delta.sub(target_delta);
                // Recheck against this slide iteration's delta. An equal
                // translation cannot produce a closing hit, even on an edge.
                if relative_delta == Vec2Fx::ZERO {
                    continue;
                }
                let Some(target) = self.bodies.get(&target_def.body) else {
                    continue;
                };
                let target_position = relative_vec(&self.config, target.pose.position)?;
                // Only a closing surface hit counts; edges and chains are thin solids whose
                // segments are cast in ascending index, so the lower segment wins a tie.
                let closing = |hit: crate::cast::CastHit| {
                    hit.normal
                        .filter(|&normal| crate::collide::dot_raw(relative_delta, normal) < 0)
                        .map(|normal| (hit.toi, normal))
                };
                let found = match &target_def.shape {
                    ColliderShape::Convex(target_shape) => {
                        let target_convex = place_shape(
                            target_shape,
                            target_position,
                            target.pose.rotation,
                            target_def.local_pose,
                        );
                        crate::cast::cast(&moving, &target_convex, relative_delta).and_then(closing)
                    }
                    _ => place_segments(
                        &target_def.shape,
                        target_position,
                        target.pose.rotation,
                        target_def.local_pose,
                    )
                    .into_iter()
                    .filter_map(|(_, segment)| {
                        geom::segment_cast(&moving, &segment, relative_delta).and_then(closing)
                    })
                    .fold(None, |first: Option<(Fx, Vec2Fx)>, hit| {
                        first.filter(|known| known.0 <= hit.0).or(Some(hit))
                    }),
                };
                let Some((toi, normal)) = found else {
                    continue;
                };
                if best.is_none_or(|(known, _, _, _)| toi < known) {
                    let restitution = def.material.mix(target_def.material).restitution;
                    best = Some((toi, normal, restitution, target_delta));
                }
            }
        }
        Ok(best)
    }

    /// The query engine (fixed rule 4): the earliest hit of `probe` moving by `delta` over every
    /// collider the filter admits, skipping parked bodies. Ties go to the lower collider ID (the
    /// ascending walk keeps the first), then the lower tile coordinate, then the lower segment.
    fn query_hit(
        &self,
        probe: &Convex,
        delta: Vec2Fx,
        filter: QueryFilter,
    ) -> Result<Option<FeatureHit>, PhysicsError> {
        let mut best: Option<FeatureHit> = None;
        let entries = self.queries.0.get_or_init(|| {
            self.topology
                .colliders
                .iter()
                .map(|(&id, def)| {
                    let bounds = match &def.shape {
                        ColliderShape::Convex(shape) if !self.topology.is_parked(def.body) => {
                            self.bodies.get(&def.body).and_then(|body| {
                                let position =
                                    relative_vec(&self.config, body.pose.position).ok()?;
                                Some(
                                    place_shape(
                                        shape,
                                        position,
                                        body.pose.rotation,
                                        def.local_pose,
                                    )
                                    .bounds(),
                                )
                            })
                        }
                        // Leave feature queries and any errors to the original filtered walk.
                        _ => None,
                    };
                    QueryEntry { id, bounds }
                })
                .collect()
        });
        let (low, high) = probe.bounds();
        // A gap larger than the full travel distance lets conservative advancement
        // jump to the endpoint. Keep a raw unit for length truncation and retain
        // near misses where the cast iteration budget can yield a conservative hit.
        let reach = i64::from(delta.length_raw()) + 1;
        let beyond = |a: Fx, b: Fx| i64::from(a.0) - i64::from(b.0) > reach;
        for &QueryEntry { id, bounds } in entries {
            if let Some((min, max)) = bounds
                && (beyond(min.x, high.x)
                    || beyond(min.y, high.y)
                    || beyond(low.x, max.x)
                    || beyond(low.y, max.y))
            {
                continue;
            }
            let def = &self.topology.colliders[&id];
            let view = ColliderView {
                id,
                body: def.body,
                filter: def.filter,
                kind: def.kind,
            };
            if self.topology.is_parked(def.body) || !crate::filter::query_pair(filter, view) {
                continue;
            }
            let Some(body) = self.bodies.get(&def.body) else {
                continue;
            };
            let position = relative_vec(&self.config, body.pose.position)?;
            let found = match &def.shape {
                ColliderShape::Convex(shape) => {
                    let target = place_shape(shape, position, body.pose.rotation, def.local_pose);
                    crate::cast::cast(probe, &target, delta).map(|hit| (hit, None, None))
                }
                ColliderShape::TileMap { bounds, solid } => {
                    cast_tile_map(probe, *bounds, solid, delta)
                        .map(|found| (found.hit, Some(found.tile), None))
                }
                ColliderShape::Edge(_) | ColliderShape::Chain(_) => {
                    let placed =
                        place_segments(&def.shape, position, body.pose.rotation, def.local_pose);
                    let mut first: Option<(crate::cast::CastHit, u32)> = None;
                    for (index, segment) in placed {
                        let hit = geom::segment_cast(probe, &segment, delta);
                        if let Some(hit) = hit
                            && first.is_none_or(|(known, _)| hit.toi < known.toi)
                        {
                            first = Some((hit, index));
                        }
                    }
                    first.map(|(hit, index)| (hit, None, Some(index)))
                }
            };
            if let Some((hit, tile, segment)) = found
                && best.is_none_or(|known| hit.toi < known.hit.toi)
            {
                let hit = Hit {
                    toi: hit.toi,
                    collider: id,
                    tile,
                    normal: hit.normal,
                };
                best = Some(FeatureHit { hit, segment });
            }
        }
        Ok(best)
    }

    /// Moves a CCD body ahead of a kinematic body whose target teleported through it this tick.
    fn kinematic_shove<'a>(
        &self,
        id: BodyId,
        delta: Vec2Fx,
        disabled: &BTreeSet<(BodyId, BodyId)>,
        targets: &mut [ShoveTarget<'_>],
        candidates: impl Iterator<Item = (&'a ColliderId, &'a ColliderDef)> + Clone,
    ) -> Result<Vec2Fx, PhysicsError> {
        let owner = self.bodies.get(&id).ok_or(PhysicsError::MissingBody(id))?;
        let center = relative_vec(&self.config, owner.pose.position)?;
        let mut delta = delta;
        for candidate in targets {
            let target_id = candidate.id;
            let target_def = candidate.def;
            let direction = candidate.direction;
            if target_def.body == id || disabled.contains(&ordered_pair(id, target_def.body)) {
                continue;
            }
            let ColliderShape::Convex(shape) = &target_def.shape else {
                continue;
            };
            let Some(target) = self.bodies.get(&target_def.body) else {
                continue;
            };
            let position = relative_vec(&self.config, target.pose.position)?;
            let target_shape = candidate.placed.get_or_insert_with(|| {
                place_shape(shape, position, target.pose.rotation, target_def.local_pose)
            });
            for (&collider, def) in candidates.clone() {
                if def.body != id {
                    continue;
                }
                let ColliderShape::Convex(shape) = &def.shape else {
                    continue;
                };
                if matches!(def.kind, ColliderKind::Sensor) {
                    continue;
                }
                let view = ColliderView {
                    id: collider,
                    body: id,
                    filter: def.filter,
                    kind: def.kind,
                };
                let target_view = ColliderView {
                    id: target_id,
                    body: target_def.body,
                    filter: target_def.filter,
                    kind: target_def.kind,
                };
                if !solid_pair(view, target_view) {
                    continue;
                }
                let moving = place_shape(shape, center, owner.pose.rotation, def.local_pose);
                let reach =
                    support_radius(&moving, direction).add(support_radius(target_shape, direction));
                if contact_manifold(&moving, target_shape).is_none()
                    && moving.center().sub(target_shape.center()).length_raw()
                        > reach.add(Fx::from_int(4)).raw() as u32
                {
                    continue;
                }
                let own_along = dot(moving.center(), direction);
                let target_along = dot(target_shape.center(), direction);
                let desired = target_along.add(reach);
                if own_along < desired {
                    let needed = desired.sub(own_along);
                    let current = dot(delta, direction);
                    if current != needed {
                        delta = delta.add(direction.scale(needed.sub(current)));
                    }
                }
            }
        }
        Ok(delta)
    }

    /// Limits a CCD body's rotation before its swept shape overlaps a static tile map or convex target.
    fn clamp_rotation<'a>(
        &self,
        id: BodyId,
        pose: Pose,
        desired: Angle,
        disabled: &BTreeSet<(BodyId, BodyId)>,
        targets: &mut [RotationTarget<'_>],
        candidates: impl Iterator<Item = (&'a ColliderId, &'a ColliderDef)> + Clone,
    ) -> Result<Option<Angle>, PhysicsError> {
        let turn = desired.0.wrapping_sub(pose.rotation.0);
        if turn == 0 {
            return Ok(None);
        }
        const STEPS: u32 = 16;
        let mut last = pose.rotation;
        for step in 1..=STEPS {
            let offset = ((u64::from(turn) * u64::from(step)) / u64::from(STEPS)) as u32;
            let angle = Angle(pose.rotation.0.wrapping_add(offset));
            if self.rotation_overlaps(
                id,
                pose.position,
                angle,
                disabled,
                targets,
                candidates.clone(),
            )? {
                let mut low = last;
                let mut high = angle;
                for _ in 0..6 {
                    let mid = Angle(((u64::from(low.0) + u64::from(high.0)) / 2) as u32);
                    if mid == low || mid == high {
                        break;
                    }
                    if self.rotation_overlaps(
                        id,
                        pose.position,
                        mid,
                        disabled,
                        targets,
                        candidates.clone(),
                    )? {
                        high = mid;
                    } else {
                        low = mid;
                    }
                }
                return Ok(Some(low));
            }
            last = angle;
        }
        Ok(None)
    }

    fn rotation_overlaps<'a>(
        &self,
        id: BodyId,
        position: WorldPos,
        rotation: Angle,
        disabled: &BTreeSet<(BodyId, BodyId)>,
        targets: &mut [RotationTarget<'_>],
        candidates: impl Iterator<Item = (&'a ColliderId, &'a ColliderDef)>,
    ) -> Result<bool, PhysicsError> {
        let owner = self.bodies.get(&id).ok_or(PhysicsError::MissingBody(id))?;
        let center = relative_vec(&self.config, position)?;
        for (&collider, def) in candidates {
            if def.body != id {
                continue;
            }
            let ColliderShape::Convex(shape) = &def.shape else {
                continue;
            };
            if matches!(def.kind, ColliderKind::Sensor) {
                continue;
            }
            let moving = place_shape(shape, center, rotation, def.local_pose);
            let view = ColliderView {
                id: collider,
                body: id,
                filter: def.filter,
                kind: def.kind,
            };
            for candidate in targets.iter_mut() {
                let target_id = candidate.id;
                let target_def = candidate.def;
                if target_def.body == id || disabled.contains(&ordered_pair(id, target_def.body)) {
                    continue;
                }
                let target_view = ColliderView {
                    id: target_id,
                    body: target_def.body,
                    filter: target_def.filter,
                    kind: target_def.kind,
                };
                if !solid_pair(view, target_view) {
                    continue;
                }
                let Some(target) = self.bodies.get(&target_def.body) else {
                    continue;
                };
                let overlaps = match &target_def.shape {
                    ColliderShape::Convex(target_shape) => {
                        let target_position = relative_vec(&self.config, target.pose.position)?;
                        let target_convex = candidate.placed.get_or_insert_with(|| {
                            place_shape(
                                target_shape,
                                target_position,
                                target.pose.rotation,
                                target_def.local_pose,
                            )
                        });
                        contact_manifold(&moving, target_convex).is_some_and(|contact| {
                            contact.points.iter().any(|p| p.depth > Fx::ZERO)
                        })
                    }
                    ColliderShape::TileMap { bounds, solid } => {
                        tile_map_contacts(&moving, *bounds, solid)
                            .iter()
                            .any(|contact| contact.contact.depth > Fx::ZERO)
                    }
                    ColliderShape::Edge(_) | ColliderShape::Chain(_) => {
                        let position = relative_vec(&self.config, target.pose.position)?;
                        let placed = place_segments(
                            &target_def.shape,
                            position,
                            target.pose.rotation,
                            target_def.local_pose,
                        );
                        placed.iter().any(|(_, segment)| {
                            geom::segment_contact(&moving, segment)
                                .is_some_and(|contact| contact.depth > Fx::ZERO)
                        })
                    }
                };
                if overlaps {
                    return Ok(true);
                }
            }
        }
        let _ = owner;
        Ok(false)
    }

    /// Shortens a dynamic body's translation to the first static tile wall it would cross.
    ///
    /// Only tile maps on static bodies take part; contacts still handle every convex pair. A body already touching
    /// a wall and moving into it (a chain impact the contact solver could not absorb in one solve) keeps only the
    /// part of its motion along the wall, then the cast runs again, up to three times for a corner. Returns the
    /// motion and the walls whose closing speed must be removed (or reflected, for a hit ahead) with their
    /// restitution.
    fn clamp_tile_motion<'a>(
        &self,
        id: BodyId,
        delta: Vec2Fx,
        tile_walls: &[(ColliderId, &ColliderDef)],
        candidates: impl Iterator<Item = (&'a ColliderId, &'a ColliderDef)> + Clone,
    ) -> Result<(Vec2Fx, Vec<(Vec2Fx, Fx)>), PhysicsError> {
        let mut delta = delta;
        let mut walls = Vec::new();
        for _ in 0..3 {
            if delta == Vec2Fx::ZERO {
                break;
            }
            let Some((toi, normal, restitution)) =
                self.first_tile_hit(id, delta, tile_walls, candidates.clone())?
            else {
                break;
            };
            if toi > Fx::ZERO {
                walls.push((normal, restitution));
                return Ok((delta.scale(toi), walls));
            }
            let into = Fx((crate::collide::dot_raw(delta, normal) >> 16) as i32);
            delta = delta.sub(normal.scale(into));
            walls.push((normal, Fx::ZERO));
        }
        Ok((delta, walls))
    }

    /// The earliest closing, non-internal hit of the body's solid colliders against static tile maps over
    /// `delta`: its time of impact, normal and mixed restitution. Touching hits (time zero) are included.
    fn first_tile_hit<'a>(
        &self,
        id: BodyId,
        delta: Vec2Fx,
        tile_walls: &[(ColliderId, &ColliderDef)],
        candidates: impl Iterator<Item = (&'a ColliderId, &'a ColliderDef)>,
    ) -> Result<Option<(Fx, Vec2Fx, Fx)>, PhysicsError> {
        let owner = self.bodies.get(&id).ok_or(PhysicsError::MissingBody(id))?;
        let mut best: Option<(Fx, Vec2Fx, Fx)> = None;
        for (&collider, def) in candidates {
            if def.body != id {
                continue;
            }
            let ColliderShape::Convex(shape) = &def.shape else {
                continue;
            };
            if matches!(def.kind, ColliderKind::Sensor) {
                continue;
            }
            let position = relative_vec(&self.config, owner.pose.position)?;
            let moving = place_shape(shape, position, owner.pose.rotation, def.local_pose);
            let view = ColliderView {
                id: collider,
                body: id,
                filter: def.filter,
                kind: def.kind,
            };
            for &(tile_id, tile_def) in tile_walls {
                let ColliderShape::TileMap { bounds, solid } = &tile_def.shape else {
                    continue;
                };
                let tile_view = ColliderView {
                    id: tile_id,
                    body: tile_def.body,
                    filter: tile_def.filter,
                    kind: tile_def.kind,
                };
                if !solid_pair(view, tile_view) {
                    continue;
                }
                // A cast that starts inside the contact slop reports no normal; take it from the contact instead.
                let normal_of = |hit: TileCastHit| {
                    hit.hit.normal.or_else(|| {
                        contact_manifold(&moving, &tile_shape(hit.tile))
                            .map(|contact| contact.normal)
                    })
                };
                let Some(hit) = cast_tile_map_where(&moving, *bounds, solid, delta, |hit| {
                    let Some(normal) = normal_of(hit) else {
                        return false;
                    };
                    crate::collide::dot_raw(delta, normal) < 0
                        && !seam_is_internal(&self.topology, tile_id, hit.tile, normal)
                }) else {
                    continue;
                };
                if let Some(normal) = normal_of(hit)
                    && best.is_none_or(|(toi, _, _)| hit.hit.toi < toi)
                {
                    let restitution = def.material.mix(tile_def.material).restitution;
                    best = Some((hit.hit.toi, normal, restitution));
                }
            }
        }
        Ok(best)
    }

    fn check_envelope(&self) -> Result<(), PhysicsError> {
        for (&id, body) in &self.bodies {
            if let Some(def) = self.topology.body(id)
                && matches!(def.kind, BodyKind::Dynamic { .. })
            {
                self.config
                    .validate_velocity(body.velocity.linear, body.velocity.angular)?;
            }
        }
        Ok(())
    }

    fn centered_contact(
        &self,
        a: BodyId,
        b: BodyId,
        normal: Vec2Fx,
        points: &[crate::collide::ContactPoint],
    ) -> Result<bool, PhysicsError> {
        if points.len() != 2 || points[0].depth.raw().abs_diff(points[1].depth.raw()) > 2 {
            return Ok(false);
        }
        let midpoint = Vec2Fx::new(
            points[0]
                .point
                .x
                .add(points[1].point.x)
                .div(Fx::from_int(2)),
            points[0]
                .point
                .y
                .add(points[1].point.y)
                .div(Fx::from_int(2)),
        );
        let tangent = Vec2Fx::new(normal.y.neg(), normal.x);
        for id in [a, b] {
            if !self.is_dynamic(id) {
                continue;
            }
            let body = self.bodies.get(&id).ok_or(PhysicsError::MissingBody(id))?;
            let center = relative_vec(&self.config, body.pose.position)?;
            let offset = midpoint.sub(center);
            let along = offset.x.mul(tangent.x).add(offset.y.mul(tangent.y));
            if along.raw().abs() > 1 {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn reduce_face(
        &self,
        a: BodyId,
        b: BodyId,
        normal: Vec2Fx,
        mut contact_points: Vec<crate::collide::ContactPoint>,
    ) -> Result<Vec<crate::collide::ContactPoint>, PhysicsError> {
        if self.centered_contact(a, b, normal, &contact_points)? {
            let midpoint = Vec2Fx::new(
                contact_points[0]
                    .point
                    .x
                    .add(contact_points[1].point.x)
                    .div(Fx::from_int(2)),
                contact_points[0]
                    .point
                    .y
                    .add(contact_points[1].point.y)
                    .div(Fx::from_int(2)),
            );
            let depth = contact_points[0].depth.max(contact_points[1].depth);
            contact_points = vec![crate::collide::ContactPoint {
                point: midpoint,
                depth,
            }];
        }
        Ok(contact_points)
    }

    fn disabled_contact_pairs(&self) -> BTreeSet<(BodyId, BodyId)> {
        let mut pairs = BTreeSet::new();
        for joint in self.topology.joints.values() {
            if !joint.collide_connected {
                pairs.insert(ordered_pair(joint.bodies[0], joint.bodies[1]));
            }
        }
        pairs
    }

    /// Every contact manifold, and how many broad-phase candidate pairs were tested.
    fn manifolds(&self) -> Result<(Vec<Manifold>, u32), PhysicsError> {
        let disabled = self.disabled_contact_pairs();
        let mut broad = BroadPhase::new();
        let mut placed = BTreeMap::new();
        let mut segments = BTreeMap::new();
        for (&collider, def) in &self.topology.colliders {
            match &def.shape {
                ColliderShape::Convex(shape) => {
                    let owner = self
                        .bodies
                        .get(&def.body)
                        .ok_or(PhysicsError::MissingBody(def.body))?;
                    let position = relative_vec(&self.config, owner.pose.position)?;
                    let convex = place_shape(shape, position, owner.pose.rotation, def.local_pose);
                    broad.insert(collider, def.body, &convex);
                    placed.insert(
                        collider,
                        (def.body, convex, def.kind, def.filter, def.material),
                    );
                }
                ColliderShape::TileMap { bounds, solid } => {
                    broad.insert_tiles(collider, def.body, *bounds, solid);
                }
                ColliderShape::Edge(_) | ColliderShape::Chain(_) => {
                    let owner =
                        (self.bodies.get(&def.body)).ok_or(PhysicsError::MissingBody(def.body))?;
                    let position = relative_vec(&self.config, owner.pose.position)?;
                    let placed =
                        place_segments(&def.shape, position, owner.pose.rotation, def.local_pose);
                    broad.insert_segments(collider, def.body, &placed);
                    segments.insert(collider, placed.into_iter().collect());
                }
            }
        }
        let mut manifolds = Vec::new();
        let crate::broad::Candidates {
            pairs,
            tiles: tile_pairs,
            segments: segment_pairs,
        } = broad.candidates();
        let tested = [pairs.len(), tile_pairs.len(), segment_pairs.len()];
        let tested = tested
            .iter()
            .fold(0u32, |sum, &n| sum.saturating_add(n as u32));
        for (first, second) in pairs {
            let (Some(a), Some(b)) = (placed.get(&first), placed.get(&second)) else {
                continue;
            };
            let (body_a, shape_a, kind_a, filter_a, material_a) = a;
            let (body_b, shape_b, kind_b, filter_b, material_b) = b;
            let view_a = ColliderView {
                id: first,
                body: *body_a,
                filter: *filter_a,
                kind: *kind_a,
            };
            let view_b = ColliderView {
                id: second,
                body: *body_b,
                filter: *filter_b,
                kind: *kind_b,
            };
            if !solid_pair(view_a, view_b)
                || (!self.is_dynamic(*body_a) && !self.is_dynamic(*body_b))
                || disabled.contains(&ordered_pair(*body_a, *body_b))
            {
                continue;
            }
            let Some(contact) = contact_manifold(shape_a, shape_b) else {
                continue;
            };
            let material = material_a.mix(*material_b);
            let contact_points =
                self.reduce_face(*body_a, *body_b, contact.normal, contact.points)?;
            let points = contact_points
                .into_iter()
                .enumerate()
                .map(|(slot, point)| {
                    let key = ContactKey {
                        first,
                        second,
                        feature: ContactFeature::Point(slot as u32),
                    };
                    let warm = self.contact_warm.get(&key).copied().unwrap_or_default();
                    ManifoldPoint {
                        key,
                        point: point.point,
                        depth: point.depth,
                        normal_impulse: warm.normal,
                        tangent_impulse: warm.tangent,
                        bias: Fx::ZERO,
                    }
                })
                .collect();
            let points = keep_contact_warm(points, &self.contact_warm);
            manifolds.push(Manifold {
                a: *body_a,
                b: *body_b,
                normal: contact.normal,
                friction: material.friction,
                restitution: material.restitution,
                points,
            });
        }
        let mut tile_contacts: BTreeMap<(ColliderId, ColliderId), TileContacts> = BTreeMap::new();
        let mut surfaces: BTreeMap<ColliderId, ColliderId> = BTreeMap::new();
        for (first, second, tile) in tile_pairs {
            let (convex_id, tile_id) = if placed.contains_key(&first) {
                (first, second)
            } else {
                (second, first)
            };
            let Some((body, shape, kind, filter, material)) = placed.get(&convex_id) else {
                continue;
            };
            let Some(tile_def) = self.topology.collider(tile_id) else {
                continue;
            };
            let ColliderShape::TileMap { .. } = &tile_def.shape else {
                continue;
            };
            let view = ColliderView {
                id: convex_id,
                body: *body,
                filter: *filter,
                kind: *kind,
            };
            let tile_view = ColliderView {
                id: tile_id,
                body: tile_def.body,
                filter: tile_def.filter,
                kind: tile_def.kind,
            };
            if !solid_pair(view, tile_view)
                || !self.is_dynamic(*body)
                || disabled.contains(&ordered_pair(*body, tile_def.body))
            {
                continue;
            }
            let Some(contact) = contact_manifold(shape, &tile_shape(tile)) else {
                continue;
            };
            if seam_is_internal(&self.topology, tile_id, tile, contact.normal) {
                continue;
            }
            let surface = *surfaces
                .entry(tile_id)
                .or_insert_with(|| seam_surface(&self.topology, tile_id));
            let group = tile_contacts
                .entry((convex_id, surface))
                .or_insert_with(|| TileContacts {
                    a: *body,
                    b: tile_def.body,
                    friction: material.mix(tile_def.material).friction,
                    restitution: material.mix(tile_def.material).restitution,
                    normals: BTreeMap::new(),
                });
            let normal_key = (contact.normal.x.raw(), contact.normal.y.raw());
            let normal = group
                .normals
                .entry(normal_key)
                .or_insert_with(|| TileNormalPoints {
                    normal: contact.normal,
                    points: Vec::new(),
                    tiles: Vec::new(),
                });
            for point in contact.points {
                normal.points.push(point);
                normal.tiles.push(tile);
            }
        }
        for ((first, second), group) in tile_contacts {
            for (_, normal) in group.normals {
                let normal_vector = normal.normal;
                let tiles = normal.tiles;
                let points = normal.points;
                let mut unique: Vec<(crate::collide::ContactPoint, TileCoord)> =
                    points.into_iter().zip(tiles).collect();
                unique.sort_unstable_by_key(|(point, _)| (point.point.x.0, point.point.y.0));
                let mut merged: Vec<(crate::collide::ContactPoint, TileCoord)> = Vec::new();
                for (point, tile) in unique {
                    if let Some(last) = merged.last_mut()
                        && last.0.point == point.point
                    {
                        last.0.depth = last.0.depth.max(point.depth);
                    } else {
                        merged.push((point, tile));
                    }
                }
                let tangent = Vec2Fx::new(normal_vector.y.neg(), normal_vector.x);
                let projection = |point: &crate::collide::ContactPoint| {
                    crate::collide::dot_raw(point.point, tangent)
                };
                let low = merged
                    .iter()
                    .min_by_key(|(point, _)| projection(point))
                    .copied();
                let high = merged
                    .iter()
                    .max_by_key(|(point, _)| projection(point))
                    .copied();
                if let (Some((low, low_tile)), Some((high, _))) = (low, high)
                    && tiles_connected(&normal_tiles(&merged))
                    && self.centered_contact(group.a, group.b, normal_vector, &[low, high])?
                {
                    let midpoint = Vec2Fx::new(
                        low.point.x.add(high.point.x).div(Fx::from_int(2)),
                        low.point.y.add(high.point.y).div(Fx::from_int(2)),
                    );
                    merged = vec![(
                        crate::collide::ContactPoint {
                            point: midpoint,
                            depth: low.depth.max(high.depth),
                        },
                        low_tile,
                    )];
                }
                let points = merged
                    .into_iter()
                    .map(|(point, tile)| {
                        let key = ContactKey {
                            first,
                            second,
                            feature: ContactFeature::Tile(tile),
                        };
                        let warm = self.contact_warm.get(&key).copied().unwrap_or_default();
                        ManifoldPoint {
                            key,
                            point: point.point,
                            depth: point.depth,
                            normal_impulse: warm.normal,
                            tangent_impulse: warm.tangent,
                            bias: Fx::ZERO,
                        }
                    })
                    .collect();
                let points = keep_contact_warm(points, &self.contact_warm);
                manifolds.push(Manifold {
                    a: group.a,
                    b: group.b,
                    normal: normal_vector,
                    friction: group.friction,
                    restitution: group.restitution,
                    points,
                });
            }
        }
        self.segment_manifolds(segment_pairs, &placed, &segments, &disabled, &mut manifolds)?;
        Ok((manifolds, tested))
    }

    /// Convex-to-segment manifolds: each candidate segment's manifold (`geom::raw::segment_manifold`)
    /// in ascending segment index, grouped per collider pair and normal, with identical points kept
    /// once (from the lower segment) and warm rows keyed by segment index.
    fn segment_manifolds(
        &self,
        pairs: Vec<(ColliderId, ColliderId, u32)>,
        placed: &BTreeMap<ColliderId, PlacedConvex>,
        segments: &BTreeMap<ColliderId, BTreeMap<u32, geom::Segment>>,
        disabled: &BTreeSet<(BodyId, BodyId)>,
        manifolds: &mut Vec<Manifold>,
    ) -> Result<(), PhysicsError> {
        use crate::collide::{ContactPoint, dot_raw};
        // One group per convex, line body, mixed material and normal, so a box over a seam
        // between two stitched chains still gets one manifold; each point keeps its own key.
        type Group = (Vec2Fx, Vec<(ContactPoint, ContactKey)>);
        let mut groups: BTreeMap<(ColliderId, BodyId, i32, i32), Vec<Group>> = BTreeMap::new();
        for (convex_id, line_id, index) in pairs {
            let (Some((body, shape, kind, filter, _)), Some(line_def), Some(segment)) = (
                placed.get(&convex_id),
                self.topology.collider(line_id),
                segments.get(&line_id).and_then(|lines| lines.get(&index)),
            ) else {
                continue;
            };
            let view = ColliderView {
                id: convex_id,
                body: *body,
                filter: *filter,
                kind: *kind,
            };
            let line_view = ColliderView {
                id: line_id,
                body: line_def.body,
                filter: line_def.filter,
                kind: line_def.kind,
            };
            if !solid_pair(view, line_view)
                || !self.is_dynamic(*body)
                || disabled.contains(&ordered_pair(*body, line_def.body))
            {
                continue;
            }
            let Some(contact) = geom::raw::segment_manifold(shape, segment) else {
                continue;
            };
            let mixed = placed[&convex_id].4.mix(line_def.material);
            let group = (
                convex_id,
                line_def.body,
                mixed.friction.raw(),
                mixed.restitution.raw(),
            );
            let group = groups.entry(group).or_default();
            let key = ContactKey {
                first: convex_id,
                second: line_id,
                feature: ContactFeature::Segment(index),
            };
            let points = contact.points.into_iter().map(|point| (point, key));
            match group
                .iter_mut()
                .find(|(normal, _)| *normal == contact.normal)
            {
                Some((_, known)) => known.extend(points),
                None => group.push((contact.normal, points.collect())),
            }
        }
        for ((first, line_body, friction, restitution), group) in groups {
            let Some((body, ..)) = placed.get(&first) else {
                continue;
            };
            for (normal, found) in group {
                // A flat contact needs only its two extreme points along the tangent.
                let tangent = Vec2Fx::new(normal.y.neg(), normal.x);
                let along =
                    |(point, _): &&(ContactPoint, ContactKey)| dot_raw(point.point, tangent);
                let mut merged: Vec<(ContactPoint, ContactKey)> = Vec::new();
                for (point, key) in found {
                    if merged.iter().all(|(known, _)| known.point != point.point) {
                        merged.push((point, key));
                    }
                }
                if merged.len() > 2 {
                    let (low, high) = (
                        merged.iter().min_by_key(along),
                        merged.iter().rev().max_by_key(along),
                    );
                    merged = [low, high].into_iter().flatten().copied().collect();
                }
                let contact_points: Vec<_> = merged.iter().map(|(point, _)| *point).collect();
                if self.centered_contact(*body, line_body, normal, &contact_points)? {
                    let (low, high) = (contact_points[0], contact_points[1]);
                    let midpoint = Vec2Fx::new(
                        low.point.x.add(high.point.x).div(Fx::from_int(2)),
                        low.point.y.add(high.point.y).div(Fx::from_int(2)),
                    );
                    let depth = low.depth.max(high.depth);
                    merged = vec![(
                        ContactPoint {
                            point: midpoint,
                            depth,
                        },
                        merged[0].1,
                    )];
                }
                let points = merged
                    .into_iter()
                    .map(|(point, key)| {
                        let warm = self.contact_warm.get(&key).copied().unwrap_or_default();
                        ManifoldPoint {
                            key,
                            point: point.point,
                            depth: point.depth,
                            normal_impulse: warm.normal,
                            tangent_impulse: warm.tangent,
                            bias: Fx::ZERO,
                        }
                    })
                    .collect();
                manifolds.push(Manifold {
                    a: *body,
                    b: line_body,
                    normal,
                    friction: Fx(friction),
                    restitution: Fx(restitution),
                    points: keep_contact_warm(points, &self.contact_warm),
                });
            }
        }
        Ok(())
    }

    fn solve_contacts(&mut self, moving: &BTreeSet<BodyId>) -> Result<(), PhysicsError> {
        self.stats = SolverStats::default();
        let (mut manifolds, tested) = self.manifolds()?;
        self.stats.pairs_tested = tested;
        self.touched = self.touched_pairs(&manifolds);
        let joints = self.joint_list();
        if manifolds.is_empty() && joints.is_empty() {
            self.joint_warm
                .retain(|id, _| self.topology.joints.contains_key(id));
            self.contact_warm.clear();
            self.update_independent_sleep();
            return Ok(());
        }

        // Solving changes impulses and poses, never the contact or joint endpoints.
        let islands = self.islands(&manifolds, &joints);
        self.wake_islands(&manifolds, &joints, moving, &islands);
        if !manifolds.is_empty() {
            for manifold in &mut manifolds {
                if manifold.restitution > Fx::ZERO {
                    for point in &mut manifold.points {
                        let closing = self.relative_velocity(
                            manifold.a,
                            manifold.b,
                            point.point,
                            manifold.normal,
                        )?;
                        if closing < Fx(-65_536) {
                            point.bias = manifold.restitution.mul(closing.neg());
                        }
                    }
                }
            }
        }
        let mut island_of = BTreeMap::new();
        for (index, island) in islands.iter().enumerate() {
            for &body in island {
                island_of.insert(body, index);
            }
        }
        let awake: Vec<bool> = islands
            .iter()
            .map(|island| {
                island
                    .iter()
                    .any(|id| self.bodies.get(id).is_some_and(|body| !body.sleeping))
            })
            .collect();
        let mut contacts: Vec<Vec<usize>> = vec![Vec::new(); islands.len()];
        let mut joint_rows: Vec<Vec<usize>> = vec![Vec::new(); islands.len()];
        for (index, manifold) in manifolds.iter().enumerate() {
            let anchor = if self.is_dynamic(manifold.a) {
                manifold.a
            } else {
                manifold.b
            };
            if let Some(&island) = island_of.get(&anchor) {
                contacts[island].push(index);
            }
        }
        for (index, (_, joint)) in joints.iter().enumerate() {
            let anchor = if self.is_dynamic(joint.bodies[0]) {
                joint.bodies[0]
            } else if self.is_dynamic(joint.bodies[1]) {
                joint.bodies[1]
            } else {
                continue;
            };
            if let Some(&island) = island_of.get(&anchor) {
                joint_rows[island].push(index);
            }
        }
        for island in 0..islands.len() {
            let rows = contacts[island]
                .iter()
                .map(|&index| manifolds[index].points.len() as u32 * 2)
                .sum::<u32>()
                .saturating_add(
                    joint_rows[island]
                        .iter()
                        .map(|&index| joint_row_count(&joints[index].1))
                        .sum::<u32>(),
                );
            if awake[island] {
                self.stats.awake_rows = self.stats.awake_rows.saturating_add(rows);
            } else {
                self.stats.sleeping_rows = self.stats.sleeping_rows.saturating_add(rows);
            }
        }

        self.joint_warm
            .retain(|id, _| self.topology.joints.contains_key(id));
        for (id, _) in &joints {
            self.joint_warm.entry(*id).or_default();
        }
        let mut warm = std::mem::take(&mut self.joint_warm);
        for island in 0..islands.len() {
            if !awake[island] {
                continue;
            }
            for &index in &joint_rows[island] {
                let (id, joint) = &joints[index];
                self.apply_joint_warm(*id, joint, &warm)?;
            }
            self.warm_start_contacts(&manifolds, &contacts[island])?;
        }

        let velocity_iterations = self.config.solver.iterations.max(1);
        let mut converged = vec![false; islands.len()];
        for pass in 0..velocity_iterations {
            for step in 0..islands.len() {
                let island = if pass % 2 == 1 {
                    islands.len() - 1 - step
                } else {
                    step
                };
                if !awake[island] || converged[island] {
                    continue;
                }
                let start = self.stats.solved_rows;
                let mut changed = false;
                if pass % 2 == 1 {
                    for &index in contacts[island].iter().rev() {
                        changed |= self.solve_manifold(&mut manifolds, index)?;
                    }
                    for &index in joint_rows[island].iter().rev() {
                        let (id, joint) = &joints[index];
                        self.solve_joint(*id, joint, &mut warm)?;
                    }
                } else {
                    for &index in &contacts[island] {
                        changed |= self.solve_manifold(&mut manifolds, index)?;
                    }
                    for &index in &joint_rows[island] {
                        let (id, joint) = &joints[index];
                        self.solve_joint(*id, joint, &mut warm)?;
                    }
                }
                // No row applied a delta. With no joint rows or dynamic
                // links to another island, reversing row order is also a
                // fixed point. Preserve the public logical solve count.
                if !changed && joint_rows[island].is_empty() {
                    converged[island] = true;
                    let rows = self.stats.solved_rows - start;
                    let remaining = velocity_iterations - pass - 1;
                    self.stats.solved_rows = self
                        .stats
                        .solved_rows
                        .saturating_add(rows.saturating_mul(remaining));
                }
            }
        }
        for island in 0..islands.len() {
            if !awake[island] {
                continue;
            }
            if !contacts[island].is_empty() {
                self.shock(&manifolds, &contacts[island])?;
                self.position_correct(&mut manifolds, &contacts[island])?;
            }
            if !joint_rows[island].is_empty() {
                self.position_correct_joint_indices(&joints, &joint_rows[island])?;
            }
        }
        self.joint_warm = warm;
        self.contact_warm = manifolds
            .iter()
            .flat_map(|manifold| {
                manifold.points.iter().map(|point| {
                    (
                        point.key,
                        ContactImpulse {
                            normal: point.normal_impulse,
                            tangent: point.tangent_impulse,
                        },
                    )
                })
            })
            .collect();
        self.update_sleep(&islands);
        Ok(())
    }

    /// The normal, turned to point from the lower collider ID's body toward the other, and the
    /// first point of each pair's first manifold.
    fn touched_pairs(
        &self,
        manifolds: &[Manifold],
    ) -> BTreeMap<(ColliderId, ColliderId), (Vec2Fx, Vec2Fx)> {
        let mut touched = BTreeMap::new();
        for manifold in manifolds {
            let Some(first) = manifold.points.first() else {
                continue;
            };
            let (low, high) = ordered_colliders(first.key.first, first.key.second);
            let low_body = self.topology.collider(low).map(|def| def.body);
            // A manifold's normal points from body b toward body a.
            let normal = if low_body == Some(manifold.a) {
                -manifold.normal
            } else {
                manifold.normal
            };
            touched.entry((low, high)).or_insert((normal, first.point));
        }
        touched
    }

    /// The begin and end edges between the touching pairs before the tick and after it, sorted by
    /// pair.
    fn contact_events(&self, before: &BTreeSet<(ColliderId, ColliderId)>) -> Vec<ContactEvent> {
        let after = touching_pairs(&self.contact_warm);
        let ends = before.difference(&after).map(|&(a, b)| ContactEvent {
            pair: [a, b],
            edge: ContactEdge::End,
            normal: None,
            point: None,
        });
        let begins = after.difference(before).map(|&(a, b)| {
            let touch = self.touched.get(&(a, b));
            ContactEvent {
                pair: [a, b],
                edge: ContactEdge::Begin,
                normal: touch.map(|&(normal, _)| normal),
                point: touch.map(|&(_, point)| self.config.origin.offset(point)),
            }
        });
        let mut events: Vec<ContactEvent> = ends.chain(begins).collect();
        events.sort_by_key(|event| event.pair);
        events
    }

    fn warm_start_contacts(
        &mut self,
        manifolds: &[Manifold],
        indices: &[usize],
    ) -> Result<(), PhysicsError> {
        for &index in indices {
            let manifold = &manifolds[index];
            if !self.active(manifold) {
                continue;
            }
            let tangent = Vec2Fx::new(manifold.normal.y.neg(), manifold.normal.x);
            for point in &manifold.points {
                let impulse = manifold
                    .normal
                    .scale(point.normal_impulse)
                    .add(tangent.scale(point.tangent_impulse));
                self.apply_contact(manifold.a, point.point, impulse)?;
                self.apply_contact(
                    manifold.b,
                    point.point,
                    Vec2Fx::new(impulse.x.neg(), impulse.y.neg()),
                )?;
            }
        }
        Ok(())
    }

    fn solve_manifold(
        &mut self,
        manifolds: &mut [Manifold],
        index: usize,
    ) -> Result<bool, PhysicsError> {
        let manifold = &mut manifolds[index];
        if !self.active(manifold) {
            return Ok(false);
        }
        self.stats.solved_rows = self
            .stats
            .solved_rows
            .saturating_add(manifold.points.len() as u32 * 2);
        let mut changed = false;
        for point in 0..manifold.points.len() {
            changed |= self.solve_normal_scalar(manifold, point)?;
        }
        for point in 0..manifold.points.len() {
            changed |= self.solve_tangent(manifold, point)?;
        }
        Ok(changed)
    }

    fn joint_list(&self) -> Vec<(JointId, JointDef)> {
        self.topology
            .joints
            .iter()
            .map(|(&id, &def)| (id, def))
            .collect()
    }

    fn solve_joint(
        &mut self,
        id: JointId,
        joint: &JointDef,
        warm: &mut BTreeMap<JointId, JointWarm>,
    ) -> Result<(), PhysicsError> {
        if !self.joint_active(joint) {
            return Ok(());
        }
        self.stats.solved_rows = self
            .stats
            .solved_rows
            .saturating_add(joint_row_count(joint));
        let stored = warm.entry(id).or_default();
        match joint.kind {
            JointKind::Revolute => {
                let first = self.world_anchor(joint.bodies[0], joint.anchors[0])?;
                let second = self.world_anchor(joint.bodies[1], joint.anchors[1])?;
                for (slot, axis) in [
                    Vec2Fx::new(Fx::ONE, Fx::ZERO),
                    Vec2Fx::new(Fx::ZERO, Fx::ONE),
                ]
                .into_iter()
                .enumerate()
                {
                    self.solve_joint_axis(joint, first, second, axis, &mut stored.linear[slot])?;
                }
            }
            JointKind::Distance { length } => {
                let first = self.world_anchor(joint.bodies[0], joint.anchors[0])?;
                let second = self.world_anchor(joint.bodies[1], joint.anchors[1])?;
                let axis = joint_axis(second.sub(first));
                let _ = length;
                self.solve_joint_axis(joint, first, second, axis, &mut stored.linear[0])?;
            }
            JointKind::Prismatic {
                local_axis_a,
                travel,
                ..
            } => {
                let first = self.world_anchor(joint.bodies[0], joint.anchors[0])?;
                let second = self.world_anchor(joint.bodies[1], joint.anchors[1])?;
                let axis = self.world_axis(joint.bodies[0], local_axis_a)?;
                let perpendicular = Vec2Fx::new(axis.y.neg(), axis.x);
                self.solve_joint_axis(joint, first, second, perpendicular, &mut stored.linear[0])?;
                self.solve_joint_angular(joint.bodies[0], joint.bodies[1], &mut stored.angular)?;
                if let Some([min, max]) = travel {
                    let offset = dot(second.sub(first), axis);
                    let along = self.relative_velocity_at(
                        joint.bodies[0],
                        first,
                        joint.bodies[1],
                        second,
                        axis,
                    )?;
                    if offset <= min && along > Fx::ZERO {
                        self.solve_joint_limit(
                            joint,
                            first,
                            second,
                            axis,
                            &mut stored.limit,
                            true,
                        )?;
                    } else if offset >= max && along < Fx::ZERO {
                        self.solve_joint_limit(
                            joint,
                            first,
                            second,
                            axis,
                            &mut stored.limit,
                            false,
                        )?;
                    } else {
                        stored.limit = Fx::ZERO;
                    }
                }
            }
            JointKind::Weld { .. } => {
                let first = self.world_anchor(joint.bodies[0], joint.anchors[0])?;
                let second = self.world_anchor(joint.bodies[1], joint.anchors[1])?;
                for (slot, axis) in [
                    Vec2Fx::new(Fx::ONE, Fx::ZERO),
                    Vec2Fx::new(Fx::ZERO, Fx::ONE),
                ]
                .into_iter()
                .enumerate()
                {
                    self.solve_joint_axis(joint, first, second, axis, &mut stored.linear[slot])?;
                }
                self.solve_joint_angular(joint.bodies[0], joint.bodies[1], &mut stored.angular)?;
            }
        }
        Ok(())
    }

    fn apply_joint_warm(
        &mut self,
        id: JointId,
        joint: &JointDef,
        warm: &BTreeMap<JointId, JointWarm>,
    ) -> Result<(), PhysicsError> {
        if !self.joint_active(joint) {
            return Ok(());
        }
        let stored = warm.get(&id).copied().unwrap_or_default();
        match joint.kind {
            JointKind::Revolute | JointKind::Weld { .. } => {
                let first = self.world_anchor(joint.bodies[0], joint.anchors[0])?;
                let second = self.world_anchor(joint.bodies[1], joint.anchors[1])?;
                for (slot, axis) in [
                    Vec2Fx::new(Fx::ONE, Fx::ZERO),
                    Vec2Fx::new(Fx::ZERO, Fx::ONE),
                ]
                .into_iter()
                .enumerate()
                {
                    let impulse = axis.scale(stored.linear[slot]);
                    self.apply_contact(joint.bodies[0], first, impulse)?;
                    self.apply_contact(
                        joint.bodies[1],
                        second,
                        Vec2Fx::new(impulse.x.neg(), impulse.y.neg()),
                    )?;
                }
                if matches!(joint.kind, JointKind::Weld { .. }) {
                    self.apply_angular(joint.bodies[0], stored.angular)?;
                    self.apply_angular(joint.bodies[1], stored.angular.neg())?;
                }
            }
            JointKind::Distance { .. } => {
                let first = self.world_anchor(joint.bodies[0], joint.anchors[0])?;
                let second = self.world_anchor(joint.bodies[1], joint.anchors[1])?;
                let axis = joint_axis(second.sub(first));
                let impulse = axis.scale(stored.linear[0]);
                self.apply_contact(joint.bodies[0], first, impulse)?;
                self.apply_contact(
                    joint.bodies[1],
                    second,
                    Vec2Fx::new(impulse.x.neg(), impulse.y.neg()),
                )?;
            }
            JointKind::Prismatic {
                local_axis_a,
                travel,
                ..
            } => {
                let first = self.world_anchor(joint.bodies[0], joint.anchors[0])?;
                let second = self.world_anchor(joint.bodies[1], joint.anchors[1])?;
                let axis = self.world_axis(joint.bodies[0], local_axis_a)?;
                let perpendicular = Vec2Fx::new(axis.y.neg(), axis.x);
                let impulse = perpendicular.scale(stored.linear[0]);
                self.apply_contact(joint.bodies[0], first, impulse)?;
                self.apply_contact(
                    joint.bodies[1],
                    second,
                    Vec2Fx::new(impulse.x.neg(), impulse.y.neg()),
                )?;
                self.apply_angular(joint.bodies[0], stored.angular)?;
                self.apply_angular(joint.bodies[1], stored.angular.neg())?;
                if let Some([min, max]) = travel {
                    let offset = dot(second.sub(first), axis);
                    if offset <= min || offset >= max {
                        let impulse = axis.scale(stored.limit);
                        self.apply_contact(joint.bodies[0], first, impulse)?;
                        self.apply_contact(
                            joint.bodies[1],
                            second,
                            Vec2Fx::new(impulse.x.neg(), impulse.y.neg()),
                        )?;
                    }
                }
            }
        }
        Ok(())
    }

    fn solve_joint_axis(
        &mut self,
        joint: &JointDef,
        first: Vec2Fx,
        second: Vec2Fx,
        axis: Vec2Fx,
        warm: &mut Fx,
    ) -> Result<(), PhysicsError> {
        let relative =
            self.relative_velocity_at(joint.bodies[0], first, joint.bodies[1], second, axis)?;
        let mass = self.effective_mass_at(joint.bodies[0], first, joint.bodies[1], second, axis)?;
        let previous = *warm;
        let lambda = previous.add(relative.neg().mul(mass));
        *warm = lambda;
        let change = lambda.sub(previous);
        if change == Fx::ZERO {
            return Ok(());
        }
        let impulse = axis.scale(change);
        self.apply_contact(joint.bodies[0], first, impulse)?;
        self.apply_contact(
            joint.bodies[1],
            second,
            Vec2Fx::new(impulse.x.neg(), impulse.y.neg()),
        )?;
        Ok(())
    }

    fn solve_joint_limit(
        &mut self,
        joint: &JointDef,
        first: Vec2Fx,
        second: Vec2Fx,
        axis: Vec2Fx,
        warm: &mut Fx,
        lower: bool,
    ) -> Result<(), PhysicsError> {
        let relative =
            self.relative_velocity_at(joint.bodies[0], first, joint.bodies[1], second, axis)?;
        let mass = self.effective_mass_at(joint.bodies[0], first, joint.bodies[1], second, axis)?;
        let previous = *warm;
        let candidate = previous.add(relative.neg().mul(mass));
        let lambda = if lower {
            candidate.min(Fx::ZERO)
        } else {
            candidate.max(Fx::ZERO)
        };
        *warm = lambda;
        let change = lambda.sub(previous);
        if change == Fx::ZERO {
            return Ok(());
        }
        let impulse = axis.scale(change);
        self.apply_contact(joint.bodies[0], first, impulse)?;
        self.apply_contact(
            joint.bodies[1],
            second,
            Vec2Fx::new(impulse.x.neg(), impulse.y.neg()),
        )?;
        Ok(())
    }

    fn solve_joint_angular(
        &mut self,
        a: BodyId,
        b: BodyId,
        warm: &mut Fx,
    ) -> Result<(), PhysicsError> {
        let inverse = self.inverse_inertia(a).add(self.inverse_inertia(b));
        if inverse <= Fx::ZERO {
            *warm = Fx::ZERO;
            return Ok(());
        }
        let relative = self
            .bodies
            .get(&a)
            .ok_or(PhysicsError::MissingBody(a))?
            .velocity
            .angular
            .sub(
                self.bodies
                    .get(&b)
                    .ok_or(PhysicsError::MissingBody(b))?
                    .velocity
                    .angular,
            );
        let previous = *warm;
        let lambda = previous.add(relative.neg().div(inverse));
        *warm = lambda;
        let change = lambda.sub(previous);
        self.apply_angular(a, change)?;
        self.apply_angular(b, change.neg())?;
        Ok(())
    }

    fn apply_angular(&mut self, id: BodyId, impulse: Fx) -> Result<(), PhysicsError> {
        let inverse = self.inverse_inertia(id);
        if inverse == Fx::ZERO {
            return Ok(());
        }
        let body = self
            .bodies
            .get_mut(&id)
            .ok_or(PhysicsError::MissingBody(id))?;
        body.velocity.angular = body.velocity.angular.add(impulse.mul(inverse));
        Ok(())
    }

    fn joint_active(&self, joint: &JointDef) -> bool {
        joint.bodies.iter().any(|id| {
            self.is_dynamic(*id) && self.bodies.get(id).is_some_and(|body| !body.sleeping)
        })
    }

    fn world_anchor(&self, id: BodyId, local: Vec2Fx) -> Result<Vec2Fx, PhysicsError> {
        let body = self.bodies.get(&id).ok_or(PhysicsError::MissingBody(id))?;
        let center = relative_vec(&self.config, body.pose.position)?;
        let (sin, cos) = sin_cos(body.pose.rotation);
        Ok(center.add(rotate(local, sin, cos)))
    }

    fn world_axis(&self, id: BodyId, local: Vec2Fx) -> Result<Vec2Fx, PhysicsError> {
        let body = self.bodies.get(&id).ok_or(PhysicsError::MissingBody(id))?;
        let (sin, cos) = sin_cos(body.pose.rotation);
        Ok(rotate(local, sin, cos).normalize_or_zero())
    }

    fn relative_velocity_at(
        &self,
        a: BodyId,
        first: Vec2Fx,
        b: BodyId,
        second: Vec2Fx,
        axis: Vec2Fx,
    ) -> Result<Fx, PhysicsError> {
        let relative = self
            .point_velocity(a, first)?
            .sub(self.point_velocity(b, second)?);
        Ok(dot(relative, axis))
    }

    fn effective_mass_at(
        &self,
        a: BodyId,
        first: Vec2Fx,
        b: BodyId,
        second: Vec2Fx,
        axis: Vec2Fx,
    ) -> Result<Fx, PhysicsError> {
        let cross = |r: Vec2Fx| r.x.mul(axis.y).sub(r.y.mul(axis.x));
        let first_cross = cross(self.lever_arm(a, first)?);
        let second_cross = cross(self.lever_arm(b, second)?);
        let inverse = self
            .inverse_mass(a)
            .add(self.inverse_mass(b))
            .add(self.inverse_inertia(a).mul(first_cross).mul(first_cross))
            .add(self.inverse_inertia(b).mul(second_cross).mul(second_cross));
        if inverse <= Fx::ZERO {
            Ok(Fx::ZERO)
        } else {
            Ok(Fx::ONE.div(inverse))
        }
    }

    fn position_correct_joints(
        &mut self,
        joints: &[(JointId, JointDef)],
    ) -> Result<(), PhysicsError> {
        for iteration in 0..self.config.solver.position_iterations.max(1) {
            for (_, joint) in joints {
                self.position_correct_joint(joint)?;
            }
            let _ = iteration;
        }
        Ok(())
    }

    fn position_correct_joint_indices(
        &mut self,
        joints: &[(JointId, JointDef)],
        indices: &[usize],
    ) -> Result<(), PhysicsError> {
        for _ in 0..self.config.solver.position_iterations.max(1) {
            for &index in indices {
                self.position_correct_joint(&joints[index].1)?;
            }
        }
        Ok(())
    }

    fn position_correct_joint(&mut self, joint: &JointDef) -> Result<(), PhysicsError> {
        if !self.joint_active(joint) {
            return Ok(());
        }
        self.stats.solved_rows = self.stats.solved_rows.saturating_add(1);
        let beta = Fx(32_768);
        let first = self.world_anchor(joint.bodies[0], joint.anchors[0])?;
        let second = self.world_anchor(joint.bodies[1], joint.anchors[1])?;
        let delta = second.sub(first);
        match joint.kind {
            JointKind::Revolute => {
                self.correct_translation(joint, delta, beta)?;
            }
            JointKind::Distance { length } => {
                let current = delta.length_raw() as i32;
                let direction = joint_axis(delta);
                let error = Fx(current - length.raw());
                self.correct_translation(joint, direction.scale(error), beta)?;
            }
            JointKind::Prismatic {
                local_axis_a,
                reference_angle,
                travel,
            } => {
                let axis = self.world_axis(joint.bodies[0], local_axis_a)?;
                let perpendicular = Vec2Fx::new(axis.y.neg(), axis.x);
                let perpendicular_error = dot(delta, perpendicular);
                self.correct_translation(joint, perpendicular.scale(perpendicular_error), beta)?;
                let offset = dot(delta, axis);
                if let Some([min, max]) = travel {
                    let error = if offset < min {
                        offset.sub(min)
                    } else if offset > max {
                        offset.sub(max)
                    } else {
                        Fx::ZERO
                    };
                    if error != Fx::ZERO {
                        self.correct_translation(joint, axis.scale(error), beta)?;
                    }
                }
                let current = self.relative_angle(joint.bodies[0], joint.bodies[1]);
                let error = reference_angle.0.wrapping_sub(current.0) as i32;
                self.correct_angle(joint, error, beta)?;
            }
            JointKind::Weld { reference_angle } => {
                self.correct_translation(joint, delta, beta)?;
                let current = self.relative_angle(joint.bodies[0], joint.bodies[1]);
                let error = reference_angle.0.wrapping_sub(current.0) as i32;
                self.correct_angle(joint, error, beta)?;
            }
        }
        Ok(())
    }

    fn correct_translation(
        &mut self,
        joint: &JointDef,
        error: Vec2Fx,
        beta: Fx,
    ) -> Result<(), PhysicsError> {
        let a = joint.bodies[0];
        let b = joint.bodies[1];
        let inverse = self.inverse_mass(a).add(self.inverse_mass(b));
        if inverse <= Fx::ZERO || error == Vec2Fx::ZERO {
            return Ok(());
        }
        let magnitude = beta.div(inverse);
        let first = error.scale(self.inverse_mass(a).mul(magnitude));
        let second = error.scale(self.inverse_mass(b).mul(magnitude));
        self.shift(a, first)?;
        self.shift(b, Vec2Fx::new(second.x.neg(), second.y.neg()))?;
        Ok(())
    }

    fn correct_angle(
        &mut self,
        joint: &JointDef,
        error: i32,
        beta: Fx,
    ) -> Result<(), PhysicsError> {
        if error == 0 {
            return Ok(());
        }
        let a = joint.bodies[0];
        let b = joint.bodies[1];
        let inverse = self.inverse_inertia(a).add(self.inverse_inertia(b));
        if inverse <= Fx::ZERO {
            return Ok(());
        }
        let magnitude = beta.div(inverse);
        let first = Fx(error).mul(self.inverse_inertia(a).mul(magnitude)).raw();
        let second = Fx(error).mul(self.inverse_inertia(b).mul(magnitude)).raw();
        self.rotate_body(a, -first)?;
        self.rotate_body(b, second)?;
        Ok(())
    }

    fn relative_angle(&self, a: BodyId, b: BodyId) -> Angle {
        let first = self
            .bodies
            .get(&a)
            .map(|body| body.pose.rotation)
            .unwrap_or_default();
        let second = self
            .bodies
            .get(&b)
            .map(|body| body.pose.rotation)
            .unwrap_or_default();
        Angle(second.0.wrapping_sub(first.0))
    }

    fn rotate_body(&mut self, id: BodyId, delta: i32) -> Result<(), PhysicsError> {
        let body = self
            .bodies
            .get_mut(&id)
            .ok_or(PhysicsError::MissingBody(id))?;
        body.pose.rotation = body.pose.rotation.wrapping_add(Angle(delta as u32));
        Ok(())
    }

    fn islands(&self, manifolds: &[Manifold], joints: &[(JointId, JointDef)]) -> Vec<Vec<BodyId>> {
        let ids: Vec<BodyId> = self
            .bodies
            .keys()
            .copied()
            .filter(|id| self.is_dynamic(*id))
            .collect();

        let mut edges: BTreeMap<BodyId, BTreeSet<BodyId>> = BTreeMap::new();
        for manifold in manifolds {
            if self.is_dynamic(manifold.a) && self.is_dynamic(manifold.b) {
                edges.entry(manifold.a).or_default().insert(manifold.b);
                edges.entry(manifold.b).or_default().insert(manifold.a);
            }
        }
        for (_, joint) in joints {
            if self.is_dynamic(joint.bodies[0]) && self.is_dynamic(joint.bodies[1]) {
                edges
                    .entry(joint.bodies[0])
                    .or_default()
                    .insert(joint.bodies[1]);
                edges
                    .entry(joint.bodies[1])
                    .or_default()
                    .insert(joint.bodies[0]);
            }
        }
        let mut visited = BTreeSet::new();
        let mut islands = Vec::new();
        for id in ids {
            if !visited.insert(id) {
                continue;
            }
            let mut stack = vec![id];
            let mut island = Vec::new();
            while let Some(current) = stack.pop() {
                island.push(current);
                if let Some(neighbors) = edges.get(&current) {
                    for &next in neighbors {
                        if visited.insert(next) {
                            stack.push(next);
                        }
                    }
                }
            }
            island.sort_unstable();
            islands.push(island);
        }
        islands
    }

    fn wake_islands(
        &mut self,
        manifolds: &[Manifold],
        joints: &[(JointId, JointDef)],
        moving: &BTreeSet<BodyId>,
        islands: &[Vec<BodyId>],
    ) {
        let mut supported = BTreeSet::new();
        for manifold in manifolds {
            if moving.contains(&manifold.a) && self.is_dynamic(manifold.b) {
                supported.insert(manifold.b);
            }
            if moving.contains(&manifold.b) && self.is_dynamic(manifold.a) {
                supported.insert(manifold.a);
            }
        }
        for (_, joint) in joints {
            for [first, second] in [joint.bodies, [joint.bodies[1], joint.bodies[0]]] {
                if moving.contains(&first) && self.is_dynamic(second) {
                    supported.insert(second);
                }
            }
        }
        for island in islands {
            let awake = island
                .iter()
                .any(|id| self.bodies.get(id).is_some_and(|body| !body.sleeping));
            let carried = island.iter().any(|id| supported.contains(id));
            if !awake && !carried {
                continue;
            }
            for id in island {
                if let Some(body) = self.bodies.get_mut(id)
                    && (body.sleeping || carried)
                {
                    body.sleeping = false;
                    body.still = 0;
                }
            }
        }
    }

    // With no contacts or joints, nothing can carry or wake another body.
    // A singleton's own counter determines when the whole island is ready.
    fn update_independent_sleep(&mut self) {
        let sleep = &self.config.sleep;
        for (&id, body) in &mut self.bodies {
            let Some(BodyKind::Dynamic { can_sleep, .. }) =
                self.topology.body(id).map(|def| def.kind)
            else {
                continue;
            };
            if can_sleep && body.below_sleep_thresholds(sleep) {
                body.still = body.still.saturating_add(1);
                if body.still >= sleep.consecutive_ticks {
                    body.sleeping = true;
                    body.velocity = Velocity::default();
                }
            } else {
                body.still = 0;
                body.sleeping = false;
            }
        }
    }

    fn update_sleep(&mut self, islands: &[Vec<BodyId>]) {
        let needed = self.config.sleep.consecutive_ticks;
        for island in islands {
            let settled = island.iter().all(|id| {
                let body = &self.bodies[id];
                let can_sleep = self.topology.body(*id).is_some_and(|def| {
                    matches!(
                        def.kind,
                        BodyKind::Dynamic {
                            can_sleep: true,
                            ..
                        }
                    )
                });
                can_sleep && body.below_sleep_thresholds(&self.config.sleep)
            });
            if settled {
                let ready = island
                    .iter()
                    .all(|id| self.bodies[id].still.saturating_add(1) >= needed);
                for id in island {
                    if let Some(body) = self.bodies.get_mut(id) {
                        body.still = body.still.saturating_add(1);
                        if ready {
                            body.sleeping = true;
                            body.velocity = Velocity::default();
                        }
                    }
                }
            } else {
                for id in island {
                    if let Some(body) = self.bodies.get_mut(id) {
                        body.still = 0;
                        body.sleeping = false;
                    }
                }
            }
        }
    }

    fn solve_normal_scalar(
        &mut self,
        manifold: &mut Manifold,
        index: usize,
    ) -> Result<bool, PhysicsError> {
        let point = &mut manifold.points[index];
        let velocity =
            self.relative_velocity(manifold.a, manifold.b, point.point, manifold.normal)?;
        // relative_velocity already validated both centers. A zero residual
        // cannot contribute, but the accumulated impulse still needs clamping.
        let residual = point.bias.sub(velocity);
        let lambda = if residual == Fx::ZERO {
            Fx::ZERO
        } else {
            residual.mul(self.effective_mass(
                manifold.a,
                manifold.b,
                point.point,
                manifold.normal,
            )?)
        };
        let previous = point.normal_impulse;
        point.normal_impulse = previous.add(lambda).max(Fx::ZERO);
        let change = point.normal_impulse.sub(previous);
        if change != Fx::ZERO {
            let impulse = manifold.normal.scale(change);
            self.apply_contact(manifold.a, point.point, impulse)?;
            self.apply_contact(
                manifold.b,
                point.point,
                Vec2Fx::new(impulse.x.neg(), impulse.y.neg()),
            )?;
        }
        Ok(change != Fx::ZERO)
    }

    fn solve_tangent(
        &mut self,
        manifold: &mut Manifold,
        index: usize,
    ) -> Result<bool, PhysicsError> {
        let point = &mut manifold.points[index];
        let tangent = Vec2Fx::new(manifold.normal.y.neg(), manifold.normal.x);
        let velocity = self.relative_velocity(manifold.a, manifold.b, point.point, tangent)?;
        let limit = manifold.friction.mul(point.normal_impulse);
        // A collapsed friction interval forces zero even with slip. Keep the
        // clamp and delta below to undo any previous nonzero warm impulse.
        let lambda = if limit == Fx::ZERO || velocity == Fx::ZERO {
            Fx::ZERO
        } else {
            velocity
                .neg()
                .mul(self.effective_mass(manifold.a, manifold.b, point.point, tangent)?)
        };
        let previous = point.tangent_impulse;
        point.tangent_impulse = previous.add(lambda).max(limit.neg()).min(limit);
        let change = point.tangent_impulse.sub(previous);
        if change != Fx::ZERO {
            let impulse = tangent.scale(change);
            self.apply_contact(manifold.a, point.point, impulse)?;
            self.apply_contact(
                manifold.b,
                point.point,
                Vec2Fx::new(impulse.x.neg(), impulse.y.neg()),
            )?;
        }
        Ok(change != Fx::ZERO)
    }

    fn shock(&mut self, manifolds: &[Manifold], indices: &[usize]) -> Result<(), PhysicsError> {
        for &index in indices {
            let manifold = &manifolds[index];
            if manifold.normal.y.raw() >= -16_384 || !self.is_dynamic(manifold.b) {
                continue;
            }
            let point = manifold
                .points
                .first()
                .map(|point| point.point)
                .unwrap_or_default();
            let velocity =
                self.relative_velocity(manifold.a, manifold.b, point, manifold.normal)?;
            if velocity >= Fx::ZERO {
                continue;
            }
            let mass = self.body_mass(manifold.b, point, manifold.normal)?;
            let impulse = manifold.normal.scale(velocity.mul(mass));
            self.apply_contact(manifold.b, point, impulse)?;
        }
        Ok(())
    }

    fn body_mass(&self, id: BodyId, point: Vec2Fx, axis: Vec2Fx) -> Result<Fx, PhysicsError> {
        let lever = self.lever_arm(id, point)?;
        let cross = lever.x.mul(axis.y).sub(lever.y.mul(axis.x));
        let inverse = self
            .inverse_mass(id)
            .add(self.inverse_inertia(id).mul(cross).mul(cross));
        if inverse <= Fx::ZERO {
            Ok(Fx::ZERO)
        } else {
            Ok(Fx::ONE.div(inverse))
        }
    }

    fn position_correct(
        &mut self,
        manifolds: &mut [Manifold],
        indices: &[usize],
    ) -> Result<(), PhysicsError> {
        let beta = Fx(13_107);
        for _ in 0..self.config.solver.position_iterations.max(1) {
            for &index in indices {
                self.stats.solved_rows = self.stats.solved_rows.saturating_add(1);
                let manifold = &mut manifolds[index];
                if !self.active(manifold) {
                    continue;
                }
                let depth = manifold
                    .points
                    .iter()
                    .map(|point| point.depth)
                    .max()
                    .unwrap_or(Fx::ZERO);
                let correction = depth.sub(self.config.solver.contact_slop);
                if correction <= Fx::ZERO {
                    continue;
                }
                let inverse = self
                    .inverse_mass(manifold.a)
                    .add(self.inverse_mass(manifold.b));
                if inverse <= Fx::ZERO {
                    continue;
                }
                let magnitude = correction.mul(beta).div(inverse);
                let first = magnitude.mul(self.inverse_mass(manifold.a));
                let second = magnitude.mul(self.inverse_mass(manifold.b));
                self.shift(manifold.a, manifold.normal.scale(first))?;
                let back = manifold.normal.scale(second);
                self.shift(manifold.b, Vec2Fx::new(back.x.neg(), back.y.neg()))?;
                for point in &mut manifold.points {
                    point.depth = point.depth.sub(first).sub(second);
                }
            }
        }
        Ok(())
    }

    fn shift(&mut self, id: BodyId, delta: Vec2Fx) -> Result<(), PhysicsError> {
        let pose = self
            .bodies
            .get(&id)
            .ok_or(PhysicsError::MissingBody(id))?
            .pose;
        let pose = advance(&self.config, pose, delta, pose.rotation)?;
        self.bodies
            .get_mut(&id)
            .ok_or(PhysicsError::MissingBody(id))?
            .pose = pose;
        Ok(())
    }

    fn active(&self, manifold: &Manifold) -> bool {
        let a = self
            .bodies
            .get(&manifold.a)
            .is_some_and(|body| !body.sleeping && self.is_dynamic(manifold.a));
        let b = self
            .bodies
            .get(&manifold.b)
            .is_some_and(|body| !body.sleeping && self.is_dynamic(manifold.b));
        a || b
    }

    fn relative_velocity(
        &self,
        a: BodyId,
        b: BodyId,
        point: Vec2Fx,
        axis: Vec2Fx,
    ) -> Result<Fx, PhysicsError> {
        let first = self.point_velocity(a, point)?;
        let second = self.point_velocity(b, point)?;
        let relative = first.sub(second);
        Ok(relative.x.mul(axis.x).add(relative.y.mul(axis.y)))
    }

    fn point_velocity(&self, id: BodyId, point: Vec2Fx) -> Result<Vec2Fx, PhysicsError> {
        let body = self.bodies.get(&id).ok_or(PhysicsError::MissingBody(id))?;
        let center = relative_vec(&self.config, body.pose.position)?;
        let lever = point.sub(center);
        let angular = body.velocity.angular;
        if self.at_least(2) {
            // `angular` is in turns per second, so the lever term is `tau w x r`, rounded once.
            let push = |r: Fx| {
                let raw = geom::round_div(
                    crate::split::TAU * i128::from(angular.raw()) * i128::from(r.raw()),
                    1 << 32,
                )
                .ok()
                .and_then(|raw| i32::try_from(raw).ok())
                .ok_or(PhysicsError::LimitExceeded("point velocity"))?;
                Ok::<Fx, PhysicsError>(Fx(raw))
            };
            return Ok(body
                .velocity
                .linear
                .add(Vec2Fx::new(push(lever.y.neg())?, push(lever.x)?)));
        }
        Ok(body.velocity.linear.add(Vec2Fx::new(
            angular.mul(lever.y).neg(),
            angular.mul(lever.x),
        )))
    }

    fn effective_mass(
        &self,
        a: BodyId,
        b: BodyId,
        point: Vec2Fx,
        axis: Vec2Fx,
    ) -> Result<Fx, PhysicsError> {
        let first = self.lever_arm(a, point)?;
        let second = self.lever_arm(b, point)?;
        let cross = |r: Vec2Fx| r.x.mul(axis.y).sub(r.y.mul(axis.x));
        let term = |r: Vec2Fx| cross(r).mul(cross(r));
        let inverse = self
            .inverse_mass(a)
            .add(self.inverse_mass(b))
            .add(self.inverse_inertia(a).mul(term(first)))
            .add(self.inverse_inertia(b).mul(term(second)));
        if inverse <= Fx::ZERO {
            Ok(Fx::ZERO)
        } else {
            Ok(Fx::ONE.div(inverse))
        }
    }

    fn lever_arm(&self, id: BodyId, point: Vec2Fx) -> Result<Vec2Fx, PhysicsError> {
        let body = self.bodies.get(&id).ok_or(PhysicsError::MissingBody(id))?;
        Ok(point.sub(relative_vec(&self.config, body.pose.position)?))
    }

    fn apply_contact(
        &mut self,
        id: BodyId,
        point: Vec2Fx,
        impulse: Vec2Fx,
    ) -> Result<(), PhysicsError> {
        let inverse = self.inverse_mass(id);
        if inverse == Fx::ZERO {
            return Ok(());
        }
        let lever = self.lever_arm(id, point)?;
        let angular_inverse = self.inverse_inertia(id);
        let turns = self.at_least(2);
        let body = self
            .bodies
            .get_mut(&id)
            .ok_or(PhysicsError::MissingBody(id))?;
        body.velocity.linear = body.velocity.linear.add(impulse.scale(inverse));
        let change = if turns {
            // The angular impulse `r x J / I` is in radians per second; the body stores turns per
            // second, so divide by tau, rounding once.
            let torque = i128::from(lever.x.raw()) * i128::from(impulse.y.raw())
                - i128::from(lever.y.raw()) * i128::from(impulse.x.raw());
            geom::round_div(
                torque * i128::from(angular_inverse.raw()),
                crate::split::TAU << 16,
            )
            .ok()
            .and_then(|raw| i32::try_from(raw).ok())
            .map(Fx)
            .ok_or(PhysicsError::LimitExceeded("angular impulse"))?
        } else {
            let torque = lever.x.mul(impulse.y).sub(lever.y.mul(impulse.x));
            torque.mul(angular_inverse)
        };
        body.velocity.angular = body.velocity.angular.add(change);
        Ok(())
    }

    fn is_dynamic(&self, id: BodyId) -> bool {
        self.topology
            .body(id)
            .is_some_and(|def| matches!(def.kind, BodyKind::Dynamic { .. }))
    }

    fn inverse_mass(&self, id: BodyId) -> Fx {
        match self.topology.body(id).map(|def| def.kind) {
            Some(BodyKind::Dynamic { mass, .. }) if mass > Fx::ZERO => Fx::ONE.div(mass),
            _ => Fx::ZERO,
        }
    }

    fn inverse_inertia(&self, id: BodyId) -> Fx {
        match self.topology.body(id).map(|def| def.kind) {
            Some(BodyKind::Dynamic { inertia, .. }) if inertia > Fx::ZERO => Fx::ONE.div(inertia),
            _ => Fx::ZERO,
        }
    }

    /// Refuses a step whose committed state would not fit `max_checkpoint_bytes`, so `snapshot`
    /// never reaches its `expect` (shapes and maps contract, fixed rule 14).
    fn check_checkpoint_budget(&self) -> Result<(), PhysicsError> {
        if self.state_len() > self.config.limits.max_checkpoint_bytes as usize {
            return Err(PhysicsError::LimitExceeded("checkpoint state bytes"));
        }
        Ok(())
    }

    /// The exact length of `encode_state`, counted from row counts without encoding.
    fn state_len(&self) -> usize {
        let extended = self.topology.is_extended();
        let body = if extended { 46 } else { 45 };
        let contacts: usize = (self.contact_warm.keys())
            .map(|key| match key.feature {
                ContactFeature::Tile(_) => 33,
                _ => 29,
            })
            .sum();
        28 + crate::topology::encoded_len(&self.topology)
            + body * self.bodies.len()
            + 24 * self.joint_warm.len()
            + contacts
    }

    fn encode_state(&self) -> Result<Vec<u8>, PhysicsError> {
        if self.topology.is_extended() {
            return solver_codec::encode_lnfx(&self.payload());
        }
        let topology = self.topology.encode()?;
        let mut bytes = Vec::new();
        bytes.extend(SOLVER_MAGIC);
        put_u32(&mut bytes, SOLVER_VERSION);
        put_u32(&mut bytes, self.config.solver.position_iterations);
        put_u32(
            &mut bytes,
            u32::try_from(topology.len())
                .map_err(|_| PhysicsError::LimitExceeded("checkpoint topology bytes"))?,
        );
        bytes.extend(topology);
        put_u32(
            &mut bytes,
            u32::try_from(self.bodies.len())
                .map_err(|_| PhysicsError::LimitExceeded("checkpoint body count"))?,
        );
        for (&id, body) in &self.bodies {
            put_u64(&mut bytes, id.0);
            put_pose(&mut bytes, body.pose)?;
            put_vec(&mut bytes, body.velocity.linear);
            put_fx(&mut bytes, body.velocity.angular);
            bytes.push(body.sleeping as u8);
            put_u32(&mut bytes, body.still);
        }
        put_u32(
            &mut bytes,
            u32::try_from(self.joint_warm.len())
                .map_err(|_| PhysicsError::LimitExceeded("checkpoint joint warm count"))?,
        );
        for (&id, warm) in &self.joint_warm {
            put_u64(&mut bytes, id.0);
            put_fx(&mut bytes, warm.linear[0]);
            put_fx(&mut bytes, warm.linear[1]);
            put_fx(&mut bytes, warm.angular);
            put_fx(&mut bytes, warm.limit);
        }
        put_u32(
            &mut bytes,
            u32::try_from(self.contact_warm.len())
                .map_err(|_| PhysicsError::LimitExceeded("checkpoint contact warm count"))?,
        );
        for (key, impulse) in &self.contact_warm {
            put_u64(&mut bytes, key.first.0);
            put_u64(&mut bytes, key.second.0);
            match key.feature {
                ContactFeature::Point(slot) => {
                    bytes.push(0);
                    put_u32(&mut bytes, slot);
                }
                ContactFeature::Tile(tile) => {
                    bytes.push(1);
                    put_u32(&mut bytes, tile.x as u32);
                    put_u32(&mut bytes, tile.y as u32);
                }
                ContactFeature::Segment(_) => {
                    return Err(PhysicsError::InvalidValue("LNFS feature"));
                }
            }
            put_fx(&mut bytes, impulse.normal);
            put_fx(&mut bytes, impulse.tangent);
        }
        Ok(bytes)
    }

    fn decode_state(
        id: &BackendId,
        config: &PhysicsConfig,
        bytes: &[u8],
    ) -> Result<DecodedState, PhysicsError> {
        if bytes.starts_with(b"LNFX") {
            return Self::decode_lnfx(id, config, bytes);
        }
        let mut reader = Reader::new(bytes);
        if reader.take(MAGIC_LEN)? != SOLVER_MAGIC || reader.word()? != SOLVER_VERSION {
            return Err(PhysicsError::InvalidCheckpoint);
        }
        if reader.word()? != config.solver.position_iterations {
            return Err(PhysicsError::IncompatibleCheckpoint);
        }
        let topology_len = reader.word()? as usize;
        let topology = CommandState::decode(reader.take(topology_len)?)
            .map_err(|_| PhysicsError::InvalidCheckpoint)?;
        let count = reader.word()? as usize;
        if count != topology.bodies.len() {
            return Err(PhysicsError::InvalidCheckpoint);
        }
        let mut bodies = BTreeMap::new();
        for _ in 0..count {
            let body_id = BodyId(reader.long()?);
            if !topology.bodies.contains_key(&body_id) || bodies.contains_key(&body_id) {
                return Err(PhysicsError::InvalidCheckpoint);
            }
            let body = FixedBody {
                pose: reader.pose()?,
                velocity: Velocity {
                    linear: reader.vector()?,
                    angular: reader.fx()?,
                },
                sleeping: reader.flag()?,
                still: reader.word()?,
                parked: false,
            };
            bodies.insert(body_id, body);
        }
        let warm_count = reader.word()? as usize;
        if warm_count > topology.joints.len() {
            return Err(PhysicsError::InvalidCheckpoint);
        }
        let mut joint_warm = BTreeMap::new();
        for _ in 0..warm_count {
            let joint_id = JointId(reader.long()?);
            if !topology.joints.contains_key(&joint_id) || joint_warm.contains_key(&joint_id) {
                return Err(PhysicsError::InvalidCheckpoint);
            }
            let warm = JointWarm {
                linear: [reader.fx()?, reader.fx()?],
                angular: reader.fx()?,
                limit: reader.fx()?,
            };
            joint_warm.insert(joint_id, warm);
        }
        let contact_count = reader.word()? as usize;
        if contact_count > config.limits.max_colliders as usize {
            return Err(PhysicsError::InvalidCheckpoint);
        }
        let mut contact_warm = BTreeMap::new();
        for _ in 0..contact_count {
            let first = ColliderId(reader.long()?);
            let second = ColliderId(reader.long()?);
            if !topology.colliders.contains_key(&first) || !topology.colliders.contains_key(&second)
            {
                return Err(PhysicsError::InvalidCheckpoint);
            }
            let feature = match reader.take(1)?[0] {
                0 => ContactFeature::Point(reader.word()?),
                1 => ContactFeature::Tile(TileCoord {
                    x: reader.signed()?,
                    y: reader.signed()?,
                }),
                _ => return Err(PhysicsError::InvalidCheckpoint),
            };
            let key = ContactKey {
                first,
                second,
                feature,
            };
            if contact_warm.contains_key(&key) {
                return Err(PhysicsError::InvalidCheckpoint);
            }
            contact_warm.insert(
                key,
                ContactImpulse {
                    normal: reader.fx()?,
                    tangent: reader.fx()?,
                },
            );
        }
        if !reader.is_empty() || topology.is_extended() {
            return Err(PhysicsError::InvalidCheckpoint);
        }
        Self::validate_state(id, config, (topology, bodies, joint_warm, contact_warm))
    }

    /// The extended payload: the same state with segment features and parked flags, each flag
    /// matching the topology's parked set.
    fn decode_lnfx(
        id: &BackendId,
        config: &PhysicsConfig,
        bytes: &[u8],
    ) -> Result<DecodedState, PhysicsError> {
        let payload = solver_codec::decode_lnfx(bytes)?;
        if payload.position_iterations != config.solver.position_iterations {
            return Err(PhysicsError::IncompatibleCheckpoint);
        }
        let topology = &payload.topology;
        let flags_match =
            (payload.bodies.iter()).all(|(id, row)| row.parked == topology.is_parked(*id));
        if !topology.is_extended() || !flags_match {
            return Err(PhysicsError::InvalidCheckpoint);
        }
        let contacts = payload
            .contacts
            .into_iter()
            .map(|((first, second, feature), [n, t])| {
                let key = ContactKey {
                    first,
                    second,
                    feature,
                };
                (
                    key,
                    ContactImpulse {
                        normal: n,
                        tangent: t,
                    },
                )
            });
        let state = (
            payload.topology,
            payload.bodies,
            payload.joints,
            contacts.collect(),
        );
        Self::validate_state(id, config, state)
    }

    fn payload(&self) -> solver_codec::SolverPayload {
        let contacts = self.contact_warm.iter().map(|(key, impulse)| {
            let row = (key.first, key.second, key.feature);
            (row, [impulse.normal, impulse.tangent])
        });
        solver_codec::SolverPayload {
            position_iterations: self.config.solver.position_iterations,
            topology: self.topology.clone(),
            bodies: self.bodies.clone(),
            joints: self.joint_warm.clone(),
            contacts: contacts.collect(),
        }
    }

    fn validate_state(
        id: &BackendId,
        config: &PhysicsConfig,
        (topology, bodies, joint_warm, contact_warm): DecodedState,
    ) -> Result<DecodedState, PhysicsError> {
        for (&body_id, def) in &topology.bodies {
            config
                .validate_body(*def)
                .map_err(|_| PhysicsError::InvalidCheckpoint)?;
            let body = bodies
                .get(&body_id)
                .ok_or(PhysicsError::InvalidCheckpoint)?;
            config
                .validate_pose(body.pose)
                .map_err(|_| PhysicsError::InvalidCheckpoint)?;
            match def.kind {
                BodyKind::Dynamic { .. } | BodyKind::Kinematic => {
                    config
                        .validate_velocity(body.velocity.linear, body.velocity.angular)
                        .map_err(|_| PhysicsError::InvalidCheckpoint)?;
                }
                BodyKind::Static if body.velocity != Velocity::default() => {
                    return Err(PhysicsError::InvalidCheckpoint);
                }
                BodyKind::Static => (),
            }
        }
        for def in topology.colliders.values() {
            let owner = topology
                .body(def.body)
                .ok_or(PhysicsError::InvalidCheckpoint)?;
            config
                .validate_collider(def, *owner)
                .map_err(|_| PhysicsError::InvalidCheckpoint)?;
        }
        for def in topology.joints.values() {
            config
                .validate_joint(def)
                .map_err(|_| PhysicsError::InvalidCheckpoint)?;
        }
        if id.validate().is_err() {
            return Err(PhysicsError::InvalidCheckpoint);
        }
        Ok((topology, bodies, joint_warm, contact_warm))
    }
}

impl FixedWorld {
    fn step_general(&mut self, commands: &[PhysicsCommand]) -> Result<TickResult, PhysicsError> {
        let staged = self.topology.stage(&self.config, commands)?;
        let before = touching_pairs(&self.contact_warm);
        // Stage only mutable solver rows. Keep the committed world intact until
        // all fallible work succeeds, and move the already staged topology in.
        let mut next = Self {
            topology: staged.state,
            bodies: self.bodies.clone(),
            joint_warm: self.joint_warm.clone(),
            contact_warm: self.contact_warm.clone(),
            ..Self::new(self.id.clone(), self.config.clone())
        };
        if !staged.regular.is_empty() {
            next.sync_bodies(&staged.regular);
        }
        // Only parked worlds need a filtered solve and a full copy for commit.
        let parked = (!next.topology.parked.is_empty()).then(|| {
            let full = next.topology.clone();
            (full, next.set_aside())
        });
        next.wake_on_keyed_removal(&self.topology, &staged.regular);
        let again = keyed::reinserted(&staged.regular);
        if !again.is_empty() {
            next.contact_warm
                .retain(|key, _| !again.contains(&key.first) && !again.contains(&key.second));
        }
        let moving = next.apply_commands(&staged.regular)?;
        if !staged.regular.is_empty()
            && parked.is_none()
            && before.is_empty()
            && next.separate_batch().is_some()
        {
            // A freshly populated world already proved disjoint bounds
            // before advancing. Equal linear velocities preserve that proof
            // across the insertion step. The ordinary window also verifies
            // full-turn bounds for spinners and checks the scene limits.
            // Computing it at the new poses reserves one extra step.
            if self.bodies.is_empty()
                && let Some(first) = next.bodies.values().next()
                && next
                    .bodies
                    .values()
                    .all(|b| b.velocity.linear == first.velocity.linear)
            {
                next.flight = next.flight_window().unwrap_or(0);
            }
            next.check_checkpoint_budget()?;
            *self = next;
            return Ok(TickResult {
                tick: self.topology.tick(),
                ..TickResult::default()
            });
        }
        next.check_envelope()?;
        next.integrate_velocities(&moving)?;
        next.solve_contacts(&moving)?;
        if commands.is_empty() && parked.is_none() {
            // The broad-phase bounds still describe these poses. Consume
            // one step of the window in the ordinary position pass below.
            next.flight = next.flight_window().unwrap_or(0);
        }
        let stats = next.stats;
        let ccd_clamped = next.advance_positions(&moving)?;
        let joints = next.joint_list();
        next.position_correct_joints(&joints)?;
        next.stats = stats;
        next.check_envelope()?;
        if let Some((full, aside)) = parked {
            next.topology = full;
            next.bring_back(aside);
        } else if !self.topology.parked.is_empty() {
            for body in next.bodies.values_mut() {
                body.parked = false;
            }
        }
        next.check_checkpoint_budget()?;
        // Empty batches change topology only by incrementing the tick. Include
        // warm starts and sleep counters in the comparison, not just poses.
        next.equilibrium = commands.is_empty()
            && !next.contact_warm.is_empty()
            && ccd_clamped.is_empty()
            && self.bodies == next.bodies
            && self.contact_warm == next.contact_warm
            && self.joint_warm == next.joint_warm;
        *self = next;
        let contacts = self.contact_events(&before);
        Ok(TickResult {
            tick: self.topology.tick(),
            contacts,
            ccd_clamped,
            solver: self.stats,
            ..TickResult::default()
        })
    }
}

impl PhysicsBackend for FixedWorld {
    fn id(&self) -> &BackendId {
        &self.id
    }

    fn step(&mut self, commands: &[PhysicsCommand]) -> Result<TickResult, PhysicsError> {
        if commands.is_empty() && self.equilibrium {
            // The solver is autonomous. All input rows are unchanged and
            // there can be no begin/end edges or clamps on this next tick.
            let tick = self
                .topology
                .tick
                .checked_add(1)
                .ok_or(PhysicsError::LimitExceeded("tick"))?;
            self.topology.tick = tick;
            return Ok(TickResult {
                tick,
                solver: self.stats,
                ..TickResult::default()
            });
        }
        if commands.is_empty()
            && self.flight > 0
            && let Some(result) = self.fly()
        {
            return Ok(result);
        }
        if commands.is_empty()
            && !self.contact_warm.is_empty()
            && let Some(result) = self.support_step()
        {
            return Ok(result);
        }
        self.step_general(commands)
    }

    fn body(&self, id: BodyId) -> Option<BodyState> {
        self.bodies.get(&id).map(|body| BodyState {
            pose: body.pose,
            velocity: body.velocity,
            sleeping: body.sleeping,
        })
    }

    fn topology(&self) -> Option<&CommandState> {
        Some(&self.topology)
    }
    fn raycast(
        &self,
        start: WorldPos,
        delta: Vec2Fx,
        filter: QueryFilter,
    ) -> Result<Option<Hit>, PhysicsError> {
        Ok(self
            .raycast_feature(start, delta, filter)?
            .map(|hit| hit.hit))
    }

    fn shape_cast(
        &self,
        shape: &ConvexShape,
        start: Pose,
        delta: Vec2Fx,
        filter: QueryFilter,
    ) -> Result<Option<Hit>, PhysicsError> {
        Ok(self
            .shape_cast_feature(shape, start, delta, filter)?
            .map(|hit| hit.hit))
    }

    fn raycast_feature(
        &self,
        start: WorldPos,
        delta: Vec2Fx,
        filter: QueryFilter,
    ) -> Result<Option<FeatureHit>, PhysicsError> {
        let start = self.config.validate_query(start, delta)?;
        let point = Convex::circle(Fx::ZERO).translate(relative_vec(&self.config, start)?);
        self.query_hit(&point, delta, filter)
    }

    fn shape_cast_feature(
        &self,
        shape: &ConvexShape,
        start: Pose,
        delta: Vec2Fx,
        filter: QueryFilter,
    ) -> Result<Option<FeatureHit>, PhysicsError> {
        let start = self.config.validate_shape_cast(shape, start, delta)?;
        let position = relative_vec(&self.config, start.position)?;
        let probe = place_shape(shape, position, start.rotation, LocalPose::default());
        self.query_hit(&probe, delta, filter)
    }

    fn state_hash(&self) -> StateHash {
        hash_checkpoint(&self.snapshot())
    }

    fn snapshot(&self) -> Vec<u8> {
        let state = self
            .encode_state()
            .expect("validated solver state fits its checkpoint budget");
        let encode = match self.topology.is_extended() {
            true => encode_extended_checkpoint,
            false => encode_checkpoint,
        };
        encode(&self.id, &self.config, self.topology.tick(), &state)
            .expect("validated solver envelope fits its checkpoint budget")
    }

    fn restore(&mut self, bytes: &[u8]) -> Result<(), PhysicsError> {
        let checkpoint = decode_checkpoint(&self.id, &self.config, bytes)?;
        let (topology, bodies, joint_warm, contact_warm) =
            Self::decode_state(&self.id, &self.config, checkpoint.state)?;
        if topology.tick() != checkpoint.tick
            || topology.is_extended() != is_extended_checkpoint(bytes)
        {
            return Err(PhysicsError::InvalidCheckpoint);
        }
        *self = Self {
            id: self.id.clone(),
            config: self.config.clone(),
            topology,
            bodies,
            joint_warm,
            contact_warm,
            stats: SolverStats::default(),
            queries: QueryBounds::default(),
            flight: 0,
            equilibrium: false,
            touched: BTreeMap::new(),
        };
        Ok(())
    }

    fn warm_row_counts(&self) -> (u32, u32) {
        (
            u32::try_from(self.joint_warm.len()).unwrap_or(u32::MAX),
            u32::try_from(self.contact_warm.len()).unwrap_or(u32::MAX),
        )
    }

    fn is_parked(&self, id: BodyId) -> bool {
        self.topology.is_parked(id)
    }

    fn debug_draw(&self, _flags: DebugFlags, _sink: &mut dyn DebugSink) {}
}

/// Removes and returns the entries `pick` selects.
fn take_where<K: Ord + Copy, V>(
    map: &mut BTreeMap<K, V>,
    mut pick: impl FnMut(&K, &V) -> bool,
) -> BTreeMap<K, V> {
    let keys: Vec<K> = (map.iter())
        .filter(|(k, v)| pick(k, v))
        .map(|(k, _)| *k)
        .collect();
    keys.into_iter()
        .filter_map(|k| map.remove_entry(&k))
        .collect()
}

fn ordered_colliders(a: ColliderId, b: ColliderId) -> (ColliderId, ColliderId) {
    if a <= b { (a, b) } else { (b, a) }
}

/// The collider pairs with at least one warm contact row, as ascending ID pairs.
fn touching_pairs(
    warm: &BTreeMap<ContactKey, ContactImpulse>,
) -> BTreeSet<(ColliderId, ColliderId)> {
    (warm.keys())
        .map(|key| ordered_colliders(key.first, key.second))
        .collect()
}

fn ordered_pair(a: BodyId, b: BodyId) -> (BodyId, BodyId) {
    if a <= b { (a, b) } else { (b, a) }
}

fn support_radius(shape: &Convex, direction: Vec2Fx) -> Fx {
    let center = shape.center();
    let core = shape
        .core()
        .iter()
        .map(|&vertex| dot(vertex.sub(center), direction))
        .max()
        .unwrap_or(Fx::ZERO);
    core.add(shape.radius())
}

fn dot(a: Vec2Fx, b: Vec2Fx) -> Fx {
    a.x.mul(b.x).add(a.y.mul(b.y))
}

fn joint_row_count(joint: &JointDef) -> u32 {
    match joint.kind {
        JointKind::Distance { .. } => 1,
        JointKind::Revolute => 2,
        JointKind::Prismatic { travel, .. } => 2 + u32::from(travel.is_some()),
        JointKind::Weld { .. } => 3,
    }
}

fn joint_axis(delta: Vec2Fx) -> Vec2Fx {
    let direction = delta.normalize_or_zero();
    if direction == Vec2Fx::ZERO {
        Vec2Fx::new(Fx::ONE, Fx::ZERO)
    } else {
        direction
    }
}

fn keep_contact_warm(
    mut points: Vec<ManifoldPoint>,
    warm: &BTreeMap<ContactKey, ContactImpulse>,
) -> Vec<ManifoldPoint> {
    if points.iter().all(|point| warm.contains_key(&point.key)) {
        return points;
    }
    for point in &mut points {
        point.normal_impulse = Fx::ZERO;
        point.tangent_impulse = Fx::ZERO;
    }
    points
}

fn normal_tiles(points: &[(crate::collide::ContactPoint, TileCoord)]) -> Vec<TileCoord> {
    points.iter().map(|(_, tile)| *tile).collect()
}

fn tiles_connected(tiles: &[TileCoord]) -> bool {
    let set: BTreeSet<TileCoord> = tiles.iter().copied().collect();
    let Some(&start) = set.iter().next() else {
        return true;
    };
    let mut seen = BTreeSet::new();
    let mut stack = vec![start];
    while let Some(at) = stack.pop() {
        if !seen.insert(at) {
            continue;
        }
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            if let Some(x) = at.x.checked_add(dx)
                && let Some(y) = at.y.checked_add(dy)
            {
                let next = TileCoord { x, y };
                if set.contains(&next) {
                    stack.push(next);
                }
            }
        }
    }
    seen.len() == set.len()
}

fn relative_vec(config: &PhysicsConfig, position: WorldPos) -> Result<Vec2Fx, PhysicsError> {
    let [x, y] = config.relative_raw(position)?;
    let axis = |value: i64| {
        i32::try_from(value)
            .map(Fx)
            .map_err(|_| PhysicsError::LimitExceeded("relative position"))
    };
    Ok(Vec2Fx::new(axis(x)?, axis(y)?))
}

// Fx stores one turn as Fx::ONE.raw(), Angle as 2^32. Keep the exact
// rational turn per tick and wrap the low 32 bits.
fn next_rotation(rotation: Angle, angular: Fx, hz: u32) -> Angle {
    let turn = i64::from(angular.raw()) * i64::from(Fx::ONE.raw()) / i64::from(hz);
    rotation.wrapping_add(Angle(turn as u32))
}

fn advance(
    config: &PhysicsConfig,
    pose: Pose,
    delta: Vec2Fx,
    rotation: Angle,
) -> Result<Pose, PhysicsError> {
    let [x, y] = config.relative_raw(pose.position)?;
    let axis = |value: i64| {
        i32::try_from(value)
            .map(Fx)
            .map_err(|_| PhysicsError::LimitExceeded("body position"))
    };
    let position = config.origin.offset(Vec2Fx::new(
        axis(x + i64::from(delta.x.raw()))?,
        axis(y + i64::from(delta.y.raw()))?,
    ));
    config.validate_pose(Pose { position, rotation })
}

const MAGIC_LEN: usize = 4;

fn put_u32(bytes: &mut Vec<u8>, value: u32) {
    bytes.extend(value.to_le_bytes());
}

fn put_u64(bytes: &mut Vec<u8>, value: u64) {
    bytes.extend(value.to_le_bytes());
}

fn put_fx(bytes: &mut Vec<u8>, value: Fx) {
    // Preserve the raw two's complement bits; the reader builds the same i32.
    put_u32(bytes, value.raw() as u32);
}

fn put_vec(bytes: &mut Vec<u8>, value: Vec2Fx) {
    put_fx(bytes, value.x);
    put_fx(bytes, value.y);
}

fn put_pose(bytes: &mut Vec<u8>, pose: Pose) -> Result<(), PhysicsError> {
    let position = checked_rebase(pose.position)?;
    for chunk in position.chunk {
        // The checkpoint stores each chunk index as its two's complement bits.
        put_u32(bytes, chunk as u32);
    }
    for local in position.local {
        put_fx(bytes, local);
    }
    put_u32(bytes, pose.rotation.0);
    Ok(())
}

struct Reader<'a> {
    input: &'a [u8],
}

impl<'a> Reader<'a> {
    fn new(input: &'a [u8]) -> Self {
        Self { input }
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8], PhysicsError> {
        let (head, tail) = self
            .input
            .split_at_checked(len)
            .ok_or(PhysicsError::InvalidCheckpoint)?;
        self.input = tail;
        Ok(head)
    }

    fn word(&mut self) -> Result<u32, PhysicsError> {
        Ok(u32::from_le_bytes(
            self.take(4)?.try_into().expect("word is four bytes"),
        ))
    }

    fn long(&mut self) -> Result<u64, PhysicsError> {
        Ok(u64::from_le_bytes(
            self.take(8)?.try_into().expect("long is eight bytes"),
        ))
    }

    fn fx(&mut self) -> Result<Fx, PhysicsError> {
        Ok(Fx(self.signed()?))
    }

    fn signed(&mut self) -> Result<i32, PhysicsError> {
        Ok(i32::from_le_bytes(
            self.take(4)?.try_into().expect("signed is four bytes"),
        ))
    }

    fn vector(&mut self) -> Result<Vec2Fx, PhysicsError> {
        Ok(Vec2Fx::new(self.fx()?, self.fx()?))
    }

    fn flag(&mut self) -> Result<bool, PhysicsError> {
        match self.take(1)?[0] {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(PhysicsError::InvalidCheckpoint),
        }
    }

    fn pose(&mut self) -> Result<Pose, PhysicsError> {
        let position = WorldPos {
            chunk: [self.signed()?, self.signed()?],
            local: [self.fx()?, self.fx()?],
        };
        let canonical = checked_rebase(position).map_err(|_| PhysicsError::InvalidCheckpoint)?;
        if canonical != position {
            return Err(PhysicsError::InvalidCheckpoint);
        }
        Ok(Pose {
            position,
            rotation: Angle(self.word()?),
        })
    }

    fn is_empty(&self) -> bool {
        self.input.is_empty()
    }
}

#[test]
fn contact_fixed_point_expires_on_commands_and_restore() {
    let mut world = FixedWorld::new(
        FixedFactory::default().id().clone(),
        PhysicsConfig::default(),
    );
    let mut commands = Vec::new();
    for (body, kind, y) in [
        (BodyId(1), BodyKind::Static, Fx::ratio(-199, 100)),
        (
            BodyId(2),
            BodyKind::Dynamic {
                mass: Fx::ONE,
                inertia: Fx::ONE,
                ccd: false,
                can_sleep: false,
            },
            Fx::ZERO,
        ),
    ] {
        commands.push(PhysicsCommand::InsertBody(
            body,
            BodyDef {
                kind,
                pose: Pose {
                    position: WorldPos::from_units(Fx::ZERO, y),
                    rotation: Angle(0),
                },
                velocity: Velocity::default(),
            },
        ));
        commands.push(PhysicsCommand::InsertCollider(
            ColliderId(body.0),
            ColliderDef {
                body,
                local_pose: LocalPose::default(),
                shape: ColliderShape::Convex(ConvexShape::Box {
                    half_extents: Vec2Fx::new(Fx::ONE, Fx::ONE),
                }),
                filter: CollisionFilter::ALL,
                kind: ColliderKind::Solid,
                material: Material::default(),
            },
        ));
    }
    world.step(&commands).unwrap();
    for _ in 0..60 {
        world.step(&[]).unwrap();
    }
    assert!(world.equilibrium);
    let mut reference = world.clone();
    for _ in 0..5 {
        reference.equilibrium = false;
        assert_eq!(world.step(&[]), reference.step(&[]));
        assert_eq!(world.snapshot(), reference.snapshot());
    }
    world.restore(&world.snapshot()).unwrap();
    assert!(!world.equilibrium);
    world.step(&[]).unwrap();
    assert!(world.equilibrium);
    let result = world
        .step(&[PhysicsCommand::RemoveBody(BodyId(1))])
        .unwrap();
    assert_eq!(result.contacts.len(), 1);
    assert!(!world.equilibrium);
    assert!(world.body(BodyId(2)).unwrap().velocity.linear.y < Fx::ZERO);
}
