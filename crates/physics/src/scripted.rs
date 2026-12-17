//! A deterministic tape-driven backend for fixtures. A revision identifies the entire tape.

use crate::*;
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Query {
    Ray {
        start: WorldPos,
        delta: Vec2Fx,
        filter: QueryFilter,
    },
    Shape {
        shape: ConvexShape,
        start: Pose,
        delta: Vec2Fx,
        filter: QueryFilter,
    },
}

#[derive(Clone, Debug)]
pub struct Transition {
    pub commands: Vec<PhysicsCommand>,
    pub next: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Frame {
    pub transitions: Vec<Transition>,
    pub bodies: Vec<(BodyId, BodyState)>,
    pub sensors: Vec<SensorEvent>,
    pub characters: Vec<CharacterResult>,
    pub ccd_clamped: Vec<BodyId>,
    pub queries: Vec<(Query, Option<Hit>)>,
    pub debug: Vec<DebugSegment>,
}

pub struct ScriptedFactory {
    id: BackendId,
    frames: Arc<[Frame]>,
}

impl ScriptedFactory {
    pub fn new(id: BackendId, frames: Vec<Frame>) -> Result<Self, PhysicsError> {
        id.validate()?;
        if frames.is_empty() {
            return Err(PhysicsError::InvalidValue("empty script"));
        }
        for frame in &frames {
            for (i, transition) in frame.transitions.iter().enumerate() {
                if transition.next as usize >= frames.len()
                    || frame.transitions[..i].iter().any(|earlier| {
                        earlier.commands == transition.commands || earlier.next == transition.next
                    })
                {
                    return Err(PhysicsError::InvalidValue("invalid scripted transition"));
                }
            }
        }
        Ok(Self {
            id,
            frames: frames.into(),
        })
    }

    pub fn frames(&self) -> &[Frame] {
        &self.frames
    }
}

impl PhysicsFactory for ScriptedFactory {
    /// The scripted profile replays recorded frames and runs no solver, so it supports no quality scene.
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
        Ok(Box::new(ScriptedWorld::new(
            id.clone(),
            config.validate()?,
            Arc::clone(&self.frames),
        )))
    }
}

struct ScriptedWorld {
    id: BackendId,
    config: PhysicsConfig,
    frames: Arc<[Frame]>,
    history: Vec<u32>,
    topology: CommandState,
    bodies: BTreeMap<BodyId, BodyState>,
}

impl ScriptedWorld {
    fn new(id: BackendId, config: PhysicsConfig, frames: Arc<[Frame]>) -> Self {
        Self {
            id,
            config,
            frames,
            history: Vec::new(),
            topology: CommandState::default(),
            bodies: BTreeMap::new(),
        }
    }

    fn frame(&self) -> &Frame {
        &self.frames[self.history.last().copied().unwrap_or(0) as usize]
    }

    fn query(&self, query: Query) -> Result<Option<Hit>, PhysicsError> {
        self.frame()
            .queries
            .iter()
            .find_map(|(key, hit)| (key == &query).then_some(*hit))
            .ok_or(PhysicsError::InvalidCommand("query absent from script"))
    }
}

impl PhysicsBackend for ScriptedWorld {
    fn id(&self) -> &BackendId {
        &self.id
    }

    fn step(&mut self, commands: &[PhysicsCommand]) -> Result<TickResult, PhysicsError> {
        let staged = self.topology.stage(&self.config, commands)?;
        if staged.state.tick() > u64::from(self.config.limits.max_checkpoint_bytes / 4) {
            return Err(PhysicsError::LimitExceeded("script history"));
        }
        let transition = self
            .frame()
            .transitions
            .iter()
            .find(|edge| edge.commands == commands)
            .ok_or(PhysicsError::InvalidCommand("batch absent from script"))?;
        let next = transition.next;
        let frame = &self.frames[next as usize];
        let mut topology = staged.state;
        let mut bodies = self.bodies.clone();
        for command in staged.regular {
            match command {
                PhysicsCommand::InsertBody(id, def) => {
                    bodies.insert(
                        id,
                        BodyState {
                            pose: def.pose,
                            velocity: def.velocity,
                            sleeping: false,
                        },
                    );
                }
                PhysicsCommand::RemoveBody(id) => {
                    bodies.remove(&id);
                }
                PhysicsCommand::SetKinematicTarget(id, pose) => {
                    bodies.get_mut(&id).expect("staged body").pose = pose
                }
                PhysicsCommand::SetVelocity(id, velocity) => {
                    bodies.get_mut(&id).expect("staged body").velocity = velocity
                }
                _ => (),
            }
        }
        for &(id, body) in &frame.bodies {
            let slot = bodies.get_mut(&id).ok_or(PhysicsError::MissingBody(id))?;
            // A parked body keeps its state exactly, whatever the script says.
            if !topology.is_parked(id) {
                *slot = body;
            }
        }
        for (&id, body) in &mut bodies {
            body.pose = self.config.validate_pose(body.pose)?;
            topology.commit_pose(&self.config, id, body.pose)?;
        }
        let result = TickResult {
            tick: topology.tick(),
            sensors: frame.sensors.clone(),
            contacts: Vec::new(),
            characters: frame.characters.clone(),
            ccd_clamped: frame.ccd_clamped.clone(),
            solver: SolverStats::default(),
        };
        self.history.push(next);
        self.topology = topology;
        self.bodies = bodies;
        Ok(result)
    }

    fn body(&self, id: BodyId) -> Option<BodyState> {
        self.bodies.get(&id).copied()
    }

    fn topology(&self) -> Option<&CommandState> {
        Some(&self.topology)
    }

    fn is_parked(&self, id: BodyId) -> bool {
        self.topology.is_parked(id)
    }

    fn raycast(
        &self,
        start: WorldPos,
        delta: Vec2Fx,
        filter: QueryFilter,
    ) -> Result<Option<Hit>, PhysicsError> {
        let start = self.config.validate_query(start, delta)?;
        self.query(Query::Ray {
            start,
            delta,
            filter,
        })
    }

    fn shape_cast(
        &self,
        shape: &ConvexShape,
        start: Pose,
        delta: Vec2Fx,
        filter: QueryFilter,
    ) -> Result<Option<Hit>, PhysicsError> {
        let start = self.config.validate_shape_cast(shape, start, delta)?;
        self.query(Query::Shape {
            shape: shape.clone(),
            start,
            delta,
            filter,
        })
    }

    fn state_hash(&self) -> StateHash {
        hash_checkpoint(&self.snapshot())
    }

    fn snapshot(&self) -> Vec<u8> {
        let payload: Vec<_> = self
            .history
            .iter()
            .flat_map(|node| node.to_le_bytes())
            .collect();
        let encode = match self.topology.is_extended() {
            true => encode_extended_checkpoint,
            false => encode_checkpoint,
        };
        encode(&self.id, &self.config, self.topology.tick(), &payload)
            .expect("validated scripted state fits its budget")
    }

    fn restore(&mut self, bytes: &[u8]) -> Result<(), PhysicsError> {
        let checkpoint = decode_checkpoint(&self.id, &self.config, bytes)?;
        let extended = is_extended_checkpoint(bytes);
        let parts = checkpoint.state.chunks_exact(4);
        if !parts.remainder().is_empty() || parts.len() as u64 != checkpoint.tick {
            return Err(PhysicsError::InvalidCheckpoint);
        }
        let mut restored = Self::new(
            self.id.clone(),
            self.config.clone(),
            Arc::clone(&self.frames),
        );
        for part in parts {
            let node = u32::from_le_bytes(part.try_into().expect("exact chunks"));
            let commands = restored
                .frame()
                .transitions
                .iter()
                .find(|edge| edge.next == node)
                .ok_or(PhysicsError::InvalidCheckpoint)?
                .commands
                .clone();
            restored
                .step(&commands)
                .map_err(|_| PhysicsError::InvalidCheckpoint)?;
        }
        // The frozen snapshot carries frame history only, so replay rebuilds the
        // frames and topology. The shared codec then verifies and installs the
        // topology instead of trusting the replay alone.
        let bytes = restored
            .topology
            .encode()
            .map_err(|_| PhysicsError::InvalidCheckpoint)?;
        let decoded = CommandState::decode(&bytes).map_err(|_| PhysicsError::InvalidCheckpoint)?;
        // An extended state travels only in the extended envelope, and a legacy one only in the legacy one.
        if decoded != restored.topology || decoded.is_extended() != extended {
            return Err(PhysicsError::InvalidCheckpoint);
        }
        restored.topology = decoded;
        *self = restored;
        Ok(())
    }

    fn debug_draw(&self, flags: DebugFlags, sink: &mut dyn DebugSink) {
        for &segment in &self.frame().debug {
            if flags.contains(DebugFlags::for_kind(segment.kind)) {
                sink.segment(segment);
            }
        }
    }
}
