//! The fixed-point rigid-body solver. Every batch is staged and solved on a clone, then
//! installed only when the whole tick accepts, so a rejected batch leaves no partial state.

use crate::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
struct FixedBody {
    pose: Pose,
    velocity: Velocity,
    sleeping: bool,
    still: u32,
}

impl FixedBody {
    fn new(def: &BodyDef) -> Self {
        Self {
            pose: def.pose,
            velocity: def.velocity,
            sleeping: false,
            still: 0,
        }
    }
}

/// The canonical fixed-point profile. The solver lane starts with one registered identity.
pub fn fixed_backend_id() -> BackendId {
    BackendId::new("fixed", 1, 1)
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
    fn supports(&self, _capability: Capability) -> bool {
        false
    }

    fn create(
        &self,
        id: &BackendId,
        config: &PhysicsConfig,
    ) -> Result<Box<dyn PhysicsBackend>, PhysicsError> {
        if id != &self.id {
            return Err(PhysicsError::UnsupportedBackend(id.clone()));
        }
        Ok(Box::new(FixedWorld::new(id.clone(), config.validate()?)))
    }
}

#[derive(Clone)]
pub struct FixedWorld {
    id: BackendId,
    config: PhysicsConfig,
    topology: CommandState,
    bodies: BTreeMap<BodyId, FixedBody>,
}

impl FixedWorld {
    fn new(id: BackendId, config: PhysicsConfig) -> Self {
        Self {
            id,
            config,
            topology: CommandState::default(),
            bodies: BTreeMap::new(),
        }
    }

    fn sync_bodies(&mut self, topology: &CommandState) {
        self.bodies.retain(|id, _| topology.bodies.contains_key(id));
        for (&id, def) in &topology.bodies {
            self.bodies.entry(id).or_insert_with(|| FixedBody::new(def));
        }
    }

    fn apply_commands(&mut self, commands: &[PhysicsCommand]) -> BTreeSet<BodyId> {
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
                        let quotient = |value: Fx, divisor: Fx| {
                            Fx((i64::from(value.raw()) * i64::from(Fx::ONE.raw())
                                / i64::from(divisor.raw())) as i32)
                        };
                        body.velocity.linear = body.velocity.linear.add(Vec2Fx::new(
                            quotient(linear.x, mass),
                            quotient(linear.y, mass),
                        ));
                        body.velocity.angular =
                            body.velocity.angular.add(quotient(*angular, inertia));
                        body.sleeping = false;
                        body.still = 0;
                    }
                }
                PhysicsCommand::SetKinematicTarget(id, target) => {
                    if let Some(body) = self.bodies.get_mut(id) {
                        let start =
                            relative_vec(&self.config, body.pose.position).unwrap_or_default();
                        let end = relative_vec(&self.config, target.position).unwrap_or_default();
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
                PhysicsCommand::SetFilter(id, _) | PhysicsCommand::EditTiles(id, _) => {
                    if let Some(def) = self.topology.collider(*id)
                        && let Some(body) = self.bodies.get_mut(&def.body)
                    {
                        body.sleeping = false;
                        body.still = 0;
                    }
                }
                _ => (),
            }
        }
        moving
    }

    fn integrate(&mut self, moving: &BTreeSet<BodyId>) {
        let dt = Fx::ONE.div(Fx::from_int(self.config.tick_hz as i32));
        for (&id, body) in &mut self.bodies {
            let kind = self.topology.body(id).map(|def| def.kind);
            match kind {
                Some(BodyKind::Dynamic { .. }) if !body.sleeping => {
                    body.velocity.linear = body.velocity.linear.add(self.config.gravity.scale(dt));
                    let delta = body.velocity.linear.scale(dt);
                    let rotation = body
                        .pose
                        .rotation
                        .wrapping_add(Angle(body.velocity.angular.mul(dt).0 as u32));
                    body.pose = advance(&self.config, body.pose, delta, rotation)
                        .expect("validated body remains inside its scene");
                }
                Some(BodyKind::Kinematic) if !moving.contains(&id) => {
                    body.velocity = Velocity::default();
                }
                Some(BodyKind::Static) => body.velocity = Velocity::default(),
                _ => (),
            }
        }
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
}

impl PhysicsBackend for FixedWorld {
    fn id(&self) -> &BackendId {
        &self.id
    }

    fn step(&mut self, commands: &[PhysicsCommand]) -> Result<TickResult, PhysicsError> {
        let staged = self.topology.stage(&self.config, commands)?;
        let mut next = self.clone();
        next.topology = staged.state.clone();
        next.sync_bodies(&staged.state);
        let moving = next.apply_commands(&staged.regular);
        next.check_envelope()?;
        next.integrate(&moving);
        next.check_envelope()?;
        next.topology = staged.state;
        *self = next;
        Ok(TickResult {
            tick: self.topology.tick(),
            ..TickResult::default()
        })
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
        _start: WorldPos,
        _delta: Vec2Fx,
        _filter: QueryFilter,
    ) -> Result<Option<Hit>, PhysicsError> {
        Ok(None)
    }

    fn shape_cast(
        &self,
        _shape: &ConvexShape,
        _start: Pose,
        _delta: Vec2Fx,
        _filter: QueryFilter,
    ) -> Result<Option<Hit>, PhysicsError> {
        Ok(None)
    }

    fn state_hash(&self) -> StateHash {
        hash_checkpoint(&self.snapshot())
    }

    fn snapshot(&self) -> Vec<u8> {
        let state = self.topology.encode().expect("validated topology encodes");
        encode_checkpoint(&self.id, &self.config, self.topology.tick(), &state)
            .expect("validated solver envelope fits its checkpoint budget")
    }

    fn restore(&mut self, _bytes: &[u8]) -> Result<(), PhysicsError> {
        Err(PhysicsError::InvalidCheckpoint)
    }

    fn debug_draw(&self, _flags: DebugFlags, _sink: &mut dyn DebugSink) {}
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
