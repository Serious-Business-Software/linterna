//! A test-only Game exercises the production replay and seek entry points.

use game::replay::verify;
use game::session::Session;
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View};
use physics::scripted::{Frame, ScriptedFactory, Transition};
use physics::*;

pub fn verify_replay() {
    let id = identity();
    let config = (id.name, id.revision, id.numeric_profile);
    let mut session = Session::<FixtureGame>::new(config, 9, 2).unwrap();
    let mut right = Inputs::default();
    right.players[0].axis[0] = 1;
    let first = session.step(&Inputs::default());
    let second = session.step(&right);
    let entered = session.events().to_vec();
    assert_eq!(entered.len(), 1);
    assert_eq!(entered[0].kind, "physics.enter");
    let third = session.step(&Inputs::default());
    assert_eq!(session.events()[0].kind, "physics.exit");
    let mut replay = session.record();
    assert_eq!(verify::<FixtureGame>(&replay).unwrap(), None);
    assert_eq!(session.seek(1).unwrap(), first);
    assert_eq!(session.step(&right), second);
    assert_eq!(session.events(), entered);
    assert_eq!(session.step(&Inputs::default()), third);
    replay.config[1_usize] = 2.into();
    assert!(
        verify::<FixtureGame>(&replay)
            .unwrap_err()
            .to_string()
            .contains("backend unavailable")
    );
}

struct FixtureGame;

struct FixtureState {
    config: PhysicsConfig,
    seed: u32,
    tick: u32,
    snapshot: Vec<u8>,
}

impl Clone for FixtureState {
    fn clone(&self) -> Self {
        Self {
            config: self.config.clone(),
            seed: self.seed,
            tick: self.tick,
            snapshot: self.snapshot.clone(),
        }
    }
}

impl serde::Serialize for FixtureState {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serde::Serialize::serialize(
            &(&self.config, self.seed, self.tick, &self.snapshot),
            serializer,
        )
    }
}

fn identity() -> BackendId {
    BackendId::new("scripted-replay-fixture", 1, 1)
}

fn setup(seed: u32) -> Vec<PhysicsCommand> {
    let position = WorldPos::from_units(Fx::from_int((seed % 8) as i32), Fx::ZERO);
    [BodyKind::Static, BodyKind::Kinematic]
        .into_iter()
        .enumerate()
        .flat_map(|(i, kind)| {
            let id = i as u64 + 1;
            [
                PhysicsCommand::InsertBody(
                    BodyId(id),
                    BodyDef {
                        kind,
                        pose: Pose {
                            position: if i == 0 {
                                position
                            } else {
                                position.offset(Vec2Fx::new(Fx::from_int(3), Fx::ZERO))
                            },
                            ..Pose::default()
                        },
                        velocity: Velocity::default(),
                    },
                ),
                PhysicsCommand::InsertCollider(
                    ColliderId(id),
                    ColliderDef {
                        body: BodyId(id),
                        local_pose: LocalPose::default(),
                        shape: ColliderShape::Convex(ConvexShape::Circle { radius: Fx::ONE }),
                        filter: CollisionFilter::ALL,
                        material: Material::default(),
                        kind: if i == 0 {
                            ColliderKind::Sensor
                        } else {
                            ColliderKind::Solid
                        },
                    },
                ),
            ]
        })
        .collect()
}

fn target(seed: u32, input: i8) -> PhysicsCommand {
    PhysicsCommand::SetKinematicTarget(
        BodyId(2),
        Pose {
            position: WorldPos::from_units(
                Fx::from_int((seed % 8) as i32 + 3 - 2 * i32::from(input)),
                Fx::ZERO,
            ),
            ..Pose::default()
        },
    )
}

fn edge(edge: SensorEdge) -> SensorEvent {
    SensorEvent {
        pair: [ColliderId(1), ColliderId(2)],
        edge,
    }
}

fn factory(seed: u32) -> ScriptedFactory {
    let batch = |commands, next| Transition { commands, next };
    ScriptedFactory::new(
        identity(),
        vec![
            Frame {
                transitions: vec![batch(setup(seed), 1)],
                ..Frame::default()
            },
            Frame {
                transitions: [-1, 0, 1]
                    .into_iter()
                    .map(|x| batch(vec![target(seed, x)], u32::from((x + 3) as u8)))
                    .collect(),
                ..Frame::default()
            },
            Frame {
                transitions: vec![batch(
                    vec![PhysicsCommand::RemoveCollider(ColliderId(1))],
                    5,
                )],
                ..Frame::default()
            },
            Frame {
                transitions: vec![batch(
                    vec![PhysicsCommand::RemoveCollider(ColliderId(1))],
                    5,
                )],
                ..Frame::default()
            },
            Frame {
                sensors: vec![edge(SensorEdge::Enter)],
                transitions: vec![batch(
                    vec![PhysicsCommand::RemoveCollider(ColliderId(1))],
                    6,
                )],
                ..Frame::default()
            },
            Frame::default(),
            Frame {
                sensors: vec![edge(SensorEdge::Exit)],
                ..Frame::default()
            },
        ],
    )
    .unwrap()
}

fn config_error(problem: impl ToString) -> ConfigError {
    ConfigError::Invalid {
        field: "physics".into(),
        problem: problem.to_string(),
    }
}

impl Game for FixtureGame {
    type Config = (String, u32, u32);
    type State = FixtureState;
    const NAME: &'static str = "scripted-physics-fixture";
    const TICK_RATE: u32 = 60;

    fn init(config: &Self::Config, seed: u32) -> Result<Self::State, ConfigError> {
        let id = BackendId::new(&config.0, config.1, config.2);
        let config = PhysicsConfig::default();
        let factory = factory(seed);
        let mut registry = Registry::default();
        registry
            .register(identity(), &factory)
            .map_err(config_error)?;
        let world = registry.create(&id, &config).map_err(config_error)?;
        Ok(FixtureState {
            config,
            seed,
            tick: 0,
            snapshot: world.snapshot(),
        })
    }

    fn tick(state: &mut Self::State, input: &Inputs, ctx: &mut TickCtx) {
        let factory = factory(state.seed);
        let mut world = factory.create(&identity(), &state.config).unwrap();
        world.restore(&state.snapshot).unwrap();
        let batch = match state.tick {
            0 => setup(state.seed),
            1 => vec![target(state.seed, input.players[0].axis[0])],
            _ => vec![PhysicsCommand::RemoveCollider(ColliderId(1))],
        };
        let result = world.step(&batch).unwrap();
        for event in result.sensors {
            let kind = match event.edge {
                SensorEdge::Enter => "physics.enter",
                SensorEdge::Exit => "physics.exit",
            };
            ctx.emit(kind, event.pair[0].0 as u32, event.pair[1].0 as i32);
        }
        state.snapshot = world.snapshot();
        state.tick += 1;
    }

    fn hash(state: &Self::State, hasher: &mut StateHasher) {
        let hash = hash_checkpoint(&state.snapshot);
        hasher.write_u32(hash.a);
        hasher.write_u32(hash.b);
    }

    fn draw(_: &Self::State, _: &mut DrawList) {}

    fn view(_: &Self::State) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
}
