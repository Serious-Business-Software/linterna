//! The four quality-bar scenes from the physics contract. Each is a complete scene config: its tick
//! horizon, object counts, backend pin and the solver capability it is waiting for.

use crate::scripted::{Frame, ScriptedFactory, Transition};
use crate::*;

/// Stack boxes the contract asks to settle and sleep within three seconds.
pub const STACK_BOXES: u32 = 20;
/// A three second settle window at the fixture's 60 Hz tick rate.
pub const STACK_TICKS: u32 = 180;
/// The stack scene's settle-and-sleep measurement tick.
pub const STACK_SLEEP_TICK: u32 = 150;
/// Links in the revolute chain, with one load hanging from the last link.
pub const CHAIN_LINKS: u32 = 10;
/// Bullet travel per tick in world units, with one-unit tile walls.
pub const BULLET_UNITS_PER_TICK: i32 = 2;
/// The character scene's walkable slope, in degrees.
pub const SLOPE_DEGREES: i32 = 45;
/// The character scene's maximum step height in world units.
pub const STEP_HEIGHT: Fx = Fx(32_768);
/// cos(45 degrees) in Q16.16, the contract's ground-dot threshold.
pub const GROUND_DOT_45: Fx = Fx(46_341);

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum SceneName {
    Stack,
    Joints,
    Bullets,
    Character,
}

impl SceneName {
    pub fn spec(self) -> &'static SceneSpec {
        scene(self)
    }

    pub fn backend_id(self) -> BackendId {
        let spec = self.spec();
        BackendId::new(
            spec.backend_name,
            spec.backend_revision,
            spec.numeric_profile,
        )
    }
}

/// One quality-bar scene. `solver_todo` is the clear note that the scripted tape records the harness
/// path only; the scene runs on a real solver once that lane lands.
#[derive(Clone, Copy, Debug)]
pub struct SceneSpec {
    pub scene: SceneName,
    pub title: &'static str,
    pub ticks: u32,
    pub bodies: u32,
    pub colliders: u32,
    pub joints: u32,
    pub capability: Capability,
    pub backend_name: &'static str,
    pub backend_revision: u32,
    pub numeric_profile: u32,
    pub solver_todo: &'static str,
}

pub const SCENES: [SceneSpec; 4] = [
    SceneSpec {
        scene: SceneName::Stack,
        title: "twenty boxes settle and sleep",
        ticks: STACK_TICKS,
        bodies: 1 + STACK_BOXES,
        colliders: 2 + STACK_BOXES,
        joints: 0,
        capability: Capability::StackStability,
        backend_name: "scripted-stack",
        backend_revision: 1,
        numeric_profile: 1,
        solver_todo: "TODO(solver): run the 20-box stack on the fixed solver and freeze settle, sleep \
                      and jitter bounds once contact islands and sleeping land",
    },
    SceneSpec {
        scene: SceneName::Joints,
        title: "a ten-link revolute chain carries a load",
        ticks: 120,
        bodies: 1 + CHAIN_LINKS + 1,
        colliders: 1 + CHAIN_LINKS + 1,
        joints: 1 + CHAIN_LINKS,
        capability: Capability::JointLoad,
        backend_name: "scripted-joints",
        backend_revision: 1,
        numeric_profile: 1,
        solver_todo: "TODO(solver): replace the taped chain with revolute constraints and freeze the \
                      load error bound once joints land",
    },
    SceneSpec {
        scene: SceneName::Bullets,
        title: "fast bullets stop at one-unit tile walls",
        ticks: 60,
        bodies: 1 + 4,
        colliders: 1 + 4,
        joints: 0,
        capability: Capability::CcdMotion,
        backend_name: "scripted-bullets",
        backend_revision: 1,
        numeric_profile: 1,
        solver_todo: "TODO(solver): run the bullets through continuous collision detection and freeze \
                      the no-tunnelling bound once CCD lands",
    },
    SceneSpec {
        scene: SceneName::Character,
        title: "a platformer handles slopes, steps and one-way platforms",
        ticks: 90,
        bodies: 6,
        colliders: 6,
        joints: 0,
        capability: Capability::CharacterTraversal,
        backend_name: "scripted-character",
        backend_revision: 1,
        numeric_profile: 1,
        solver_todo: "TODO(solver): run the controller through real sweeps and freeze the slope, step \
                      and one-way thresholds once the character lane lands",
    },
];

pub fn scene(name: SceneName) -> &'static SceneSpec {
    SCENES
        .iter()
        .find(|spec| spec.scene == name)
        .expect("every scene name has one spec")
}

fn at(x: i32, y: i32) -> Pose {
    Pose {
        position: WorldPos::from_units(Fx::from_int(x), Fx::from_int(y)),
        rotation: Angle(0),
    }
}

fn body(id: u64, kind: BodyKind, pose: Pose, velocity: Velocity) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind,
            pose,
            velocity,
        },
    )
}

fn collider(id: u64, body: u64, shape: ColliderShape, kind: ColliderKind) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(body),
            local_pose: LocalPose::default(),
            shape,
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind,
        },
    )
}

fn convex(shape: ConvexShape) -> ColliderShape {
    ColliderShape::Convex(shape)
}

fn dynamic(mass: i32, ccd: bool) -> BodyKind {
    BodyKind::Dynamic {
        mass: Fx::from_int(mass),
        inertia: Fx::from_int(mass),
        ccd,
        can_sleep: true,
    }
}

fn stack_setup() -> Vec<PhysicsCommand> {
    let mut commands = vec![
        body(1, BodyKind::Static, at(0, 0), Velocity::default()),
        collider(
            1,
            1,
            convex(ConvexShape::Aabb {
                half_extents: Vec2Fx::new(Fx::from_int(8), Fx(32_768)),
            }),
            ColliderKind::Solid,
        ),
    ];
    for i in 0..STACK_BOXES {
        let id = u64::from(i) + 2;
        commands.push(body(
            id,
            dynamic(1, false),
            at(0, i as i32 + 1),
            Velocity::default(),
        ));
        commands.push(collider(
            id,
            id,
            convex(ConvexShape::Box {
                half_extents: Vec2Fx::new(Fx(32_768), Fx(32_768)),
            }),
            ColliderKind::Solid,
        ));
    }
    commands.push(collider(
        22,
        1,
        convex(ConvexShape::Circle { radius: Fx::ONE }),
        ColliderKind::Sensor,
    ));
    commands
}

fn joints_setup() -> Vec<PhysicsCommand> {
    let mut commands = vec![
        body(1, BodyKind::Static, at(0, 5), Velocity::default()),
        collider(
            1,
            1,
            convex(ConvexShape::Box {
                half_extents: Vec2Fx::new(Fx(26_214), Fx(26_214)),
            }),
            ColliderKind::Solid,
        ),
    ];
    for link in 1..=CHAIN_LINKS {
        let id = u64::from(link) + 1;
        commands.push(body(
            id,
            dynamic(1, false),
            at(link as i32, 5),
            Velocity::default(),
        ));
        commands.push(collider(
            id,
            id,
            convex(ConvexShape::Box {
                half_extents: Vec2Fx::new(Fx(26_214), Fx(13_107)),
            }),
            ColliderKind::Solid,
        ));
    }
    let load = u64::from(CHAIN_LINKS) + 2;
    commands.push(body(
        load,
        dynamic(10, false),
        at(11, 5),
        Velocity::default(),
    ));
    commands.push(collider(
        load,
        load,
        convex(ConvexShape::Box {
            half_extents: Vec2Fx::new(Fx(32_768), Fx(32_768)),
        }),
        ColliderKind::Solid,
    ));
    for joint in 1..=CHAIN_LINKS + 1 {
        let a = u64::from(joint);
        commands.push(PhysicsCommand::InsertJoint(
            JointId(a),
            JointDef {
                bodies: [BodyId(a), BodyId(a + 1)],
                anchors: [
                    Vec2Fx::new(Fx(32_768), Fx::ZERO),
                    Vec2Fx::new(Fx(-32_768), Fx::ZERO),
                ],
                collide_connected: false,
                kind: JointKind::Revolute,
            },
        ));
    }
    commands
}

fn bullets_setup() -> Vec<PhysicsCommand> {
    let solid = (-4..4).map(|y| TileCoord { x: 4, y }).collect();
    let mut commands = vec![
        body(1, BodyKind::Static, at(0, 0), Velocity::default()),
        collider(
            1,
            1,
            ColliderShape::TileMap {
                bounds: TileRect {
                    min: TileCoord { x: 4, y: -4 },
                    size: [1, 8],
                },
                solid,
            },
            ColliderKind::Solid,
        ),
    ];
    for i in 0u32..4 {
        let id = u64::from(i) + 2;
        commands.push(body(
            id,
            dynamic(1, true),
            at(-4, i as i32 * 2 - 3),
            Velocity {
                linear: Vec2Fx::new(Fx::from_int(BULLET_UNITS_PER_TICK * 60), Fx::ZERO),
                angular: Fx::ZERO,
            },
        ));
        commands.push(collider(
            id,
            id,
            convex(ConvexShape::Circle { radius: Fx(16_384) }),
            ColliderKind::Solid,
        ));
    }
    commands
}

fn character_move() -> CharacterMove {
    CharacterMove {
        collider: ColliderId(6),
        delta: Vec2Fx::new(Fx(8_192), Fx::ZERO),
        skin: Fx(1),
        min_ground_dot: GROUND_DOT_45,
        max_step_height: STEP_HEIGHT,
        min_step_depth: Fx(16_384),
        snap_down: Fx(8_192),
        drop_through: None,
    }
}

fn character_setup() -> Vec<PhysicsCommand> {
    vec![
        body(1, BodyKind::Static, at(0, 0), Velocity::default()),
        collider(
            1,
            1,
            convex(ConvexShape::Box {
                half_extents: Vec2Fx::new(Fx::from_int(8), Fx(32_768)),
            }),
            ColliderKind::Solid,
        ),
        body(2, BodyKind::Static, at(2, 0), Velocity::default()),
        collider(
            2,
            2,
            convex(ConvexShape::Polygon {
                vertices: vec![
                    Vec2Fx::new(Fx::ZERO, Fx::ZERO),
                    Vec2Fx::new(Fx::from_int(2), Fx::ZERO),
                    Vec2Fx::new(Fx::ZERO, Fx::from_int(2)),
                ],
            }),
            ColliderKind::Solid,
        ),
        body(3, BodyKind::Static, at(4, 0), Velocity::default()),
        collider(
            3,
            3,
            convex(ConvexShape::Box {
                half_extents: Vec2Fx::new(Fx(32_768), Fx(16_384)),
            }),
            ColliderKind::Solid,
        ),
        body(4, BodyKind::Static, at(6, 1), Velocity::default()),
        collider(
            4,
            4,
            convex(ConvexShape::Box {
                half_extents: Vec2Fx::new(Fx::ONE, Fx(6_554)),
            }),
            ColliderKind::OneWay {
                local_normal: Vec2Fx::new(Fx::ZERO, Fx::ONE),
            },
        ),
        body(5, BodyKind::Static, at(6, 1), Velocity::default()),
        collider(
            5,
            5,
            convex(ConvexShape::Circle { radius: Fx(32_768) }),
            ColliderKind::Sensor,
        ),
        body(6, BodyKind::Kinematic, at(-6, 1), Velocity::default()),
        collider(
            6,
            6,
            convex(ConvexShape::Box {
                half_extents: Vec2Fx::new(Fx(26_214), Fx(26_214)),
            }),
            ColliderKind::Solid,
        ),
    ]
}

fn state(x: i32, y: i32, sleeping: bool) -> BodyState {
    BodyState {
        pose: at(x, y),
        velocity: Velocity::default(),
        sleeping,
    }
}

/// The ordered batch a scene sends at `tick`. Each scene slice adds its own setup and per-tick
/// commands; until then a scene sends only empty batches and its TODO above says why.
pub fn commands(spec: &SceneSpec, tick: u32) -> Vec<PhysicsCommand> {
    match (spec.scene, tick) {
        (SceneName::Stack, 0) => stack_setup(),
        (SceneName::Joints, 0) => joints_setup(),
        (SceneName::Bullets, 0) => bullets_setup(),
        (SceneName::Character, 0) => character_setup(),
        (SceneName::Character, t) if t < spec.ticks => {
            vec![PhysicsCommand::MoveCharacter(character_move())]
        }
        _ => Vec::new(),
    }
}

/// Builds the deterministic scripted tape for a scene: one transition per tick plus a final empty
/// self-loop, so a longer run keeps committing empty batches.
pub fn scripted_factory(spec: &SceneSpec) -> Result<ScriptedFactory, PhysicsError> {
    let horizon = spec.ticks as usize;
    let mut frames = vec![Frame::default(); horizon + 1];
    for (tick, frame) in frames.iter_mut().enumerate().take(horizon) {
        frame.transitions.push(Transition {
            commands: commands(spec, tick as u32),
            next: tick as u32 + 1,
        });
    }
    frames[horizon].transitions.push(Transition {
        commands: Vec::new(),
        next: horizon as u32,
    });
    for (tick, frame) in frames.iter_mut().enumerate() {
        let tick = tick as u32;
        match spec.scene {
            SceneName::Bullets if tick == 1 => frame.ccd_clamped.push(BodyId(2)),
            SceneName::Character => {
                if tick >= 1 {
                    frame.characters.push(CharacterResult {
                        collider: ColliderId(6),
                        moved: Vec2Fx::new(Fx(8_192), Fx::ZERO),
                        ground: Some(GroundHit {
                            collider: ColliderId(1),
                            normal: Vec2Fx::new(Fx::ZERO, Fx::ONE),
                        }),
                    });
                }
                if tick == 10 {
                    frame.sensors.push(SensorEvent {
                        pair: [ColliderId(5), ColliderId(6)],
                        edge: SensorEdge::Enter,
                    });
                }
                if tick == 20 {
                    frame.sensors.push(SensorEvent {
                        pair: [ColliderId(5), ColliderId(6)],
                        edge: SensorEdge::Exit,
                    });
                }
            }
            _ => {}
        }
        if spec.scene != SceneName::Stack {
            continue;
        }
        if tick == 1 {
            frame.sensors.push(SensorEvent {
                pair: [ColliderId(2), ColliderId(22)],
                edge: SensorEdge::Enter,
            });
        }
        if tick == 2 {
            frame.sensors.push(SensorEvent {
                pair: [ColliderId(2), ColliderId(22)],
                edge: SensorEdge::Exit,
            });
        }
        if tick >= STACK_SLEEP_TICK {
            for i in 0..STACK_BOXES {
                frame
                    .bodies
                    .push((BodyId(u64::from(i) + 2), state(0, i as i32 + 1, true)));
            }
        }
    }
    ScriptedFactory::new(spec_backend_id(spec), frames)
}

fn spec_backend_id(spec: &SceneSpec) -> BackendId {
    BackendId::new(
        spec.backend_name,
        spec.backend_revision,
        spec.numeric_profile,
    )
}
