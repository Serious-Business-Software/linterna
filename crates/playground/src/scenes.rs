//! Scene setup and per-tick physics commands.

use crate::{PlaygroundConfig, PlaygroundState, TICK_RATE, invalid};
use fixed::{CHUNK_SHIFT, Fx, Vec2Fx, WorldPos};
use game::ConfigError;
use physics::*;
use std::sync::Arc;

pub(crate) const FLOOR_HALF_WIDTH: i32 = 12;
pub const DROP_WALL_X: Fx = Fx(770_048);
pub const DROP_WALL_CENTER_Y: Fx = Fx(229_376);
pub const DROP_WALL_HALF: Vec2Fx = Vec2Fx::new(Fx(16_384), Fx(262_144));
pub(crate) const BOUNCE_RADII: [i32; 5] = [26_214, 32_768, 39_322, 45_875, 52_429];
pub(crate) const SLIDE_ANGLE: Angle = Angle(238_609_294);
pub const SLIDE_RAMP_CENTER_RAW: (i32, i32) = (0, 35_909);
pub const SLIDE_RAMP_HALF: Fx = Fx(589_824);
pub const SLIDE_FLOOR_TOP: Fx = Fx(-196_608);
pub const SLIDE_FLOOR_HALF_WIDTH: Fx = Fx(622_592);
pub const SLIDE_WALL_X: Fx = Fx(-655_360);
pub const SLIDE_WALL_INNER_X: Fx = Fx(-622_592);
pub const SLIDE_RIGHT_WALL_X: Fx = Fx(655_360);
pub const SLIDE_RIGHT_WALL_INNER_X: Fx = Fx(622_592);
pub const SLIDE_WALL_CENTER_Y: Fx = Fx(32_768);
pub const SLIDE_WALL_HALF_HEIGHT: Fx = Fx(229_376);
pub const STACK_WALL_X: Fx = Fx(622_592);
pub const STACK_WALL_INNER_X: Fx = Fx(491_520);
pub const STACK_WALL_HALF: Fx = Fx(131_072);
pub const STACK_WALL_CENTER_Y: Fx = Fx(262_144);
pub const STACK_WALL_HALF_HEIGHT: Fx = Fx(327_680);
pub const STACK_WALL_TOP: Fx = Fx(589_824);
/// The underside of the ceiling that closes the stack scene, so a box thrown upward falls back in.
pub const STACK_CEILING_BOTTOM: Fx = Fx(589_824);
pub const STACK_CEILING_HALF: Vec2Fx = Vec2Fx::new(Fx(753_664), Fx(32_768));
pub const STACK_CEILING_CENTER_Y: Fx = Fx(622_592);
pub(crate) const STACK_SIZE: u64 = 6;
pub(crate) const BALL_ID: u64 = 8;
pub(crate) const LAUNCH_TICK: u32 = 120;
pub const WALK_SLOPE_ANGLE: Angle = Angle(4_122_231_751);
pub const WALK_RAMP_CENTER_RAW: (i32, i32) = (184_252, 66_577);
pub const WALK_RAMP_HALF: Fx = Fx(131_072);
pub const WALK_FLOOR_TOP: Fx = Fx(65_536);
pub const WALK_LEDGE_TOP: Fx = Fx(131_072);
pub const WALK_TILE_DRAW_HALF: Fx = Fx(30_000);
pub(crate) const WALK_SPEED: i32 = 30;
pub(crate) const WALKER_ID: u64 = 2;
/// The bullet scene's wall: one tile thick at this tile column, five tiles tall above the floor row.
pub const BULLET_WALL_X: i32 = 7;
/// The five fired balls, in firing order.
pub const BULLET_BALLS: [u64; 5] = [2, 3, 4, 5, 6];
/// Ticks between shots; the first is fired at this tick too.
pub(crate) const BULLET_EVERY: u32 = 40;
pub(crate) const BULLET_RADIUS: Fx = Fx(16_384);

pub(crate) fn world(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn absolute_x(position: WorldPos) -> i32 {
    let raw = (i64::from(position.chunk[0]) << CHUNK_SHIFT) + i64::from(position.local[0].raw());
    raw as i32
}

pub(crate) fn hundredths(n: i32) -> Fx {
    Fx::from_int(n).div(Fx::from_int(100))
}

pub(crate) fn body(id: u64, kind: BodyKind, at: WorldPos, velocity: Velocity) -> PhysicsCommand {
    rotated_body(id, kind, at, Angle(0), velocity)
}

pub(crate) fn rotated_body(
    id: u64,
    kind: BodyKind,
    at: WorldPos,
    rotation: Angle,
    velocity: Velocity,
) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind,
            pose: Pose {
                position: at,
                rotation,
            },
            velocity,
        },
    )
}

pub(crate) fn dynamic(mass: i32) -> BodyKind {
    dynamic_with_ccd(mass, false)
}

pub(crate) fn dynamic_with_ccd(mass: i32, ccd: bool) -> BodyKind {
    BodyKind::Dynamic {
        mass: Fx::from_int(mass),
        inertia: Fx::from_int(mass),
        ccd,
        can_sleep: true,
    }
}

pub(crate) fn collider(
    id: u64,
    owner: u64,
    shape: ColliderShape,
    material: Material,
) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(owner),
            local_pose: LocalPose::default(),
            shape,
            filter: CollisionFilter::ALL,
            material,
            kind: ColliderKind::Solid,
        },
    )
}

pub(crate) fn floor_commands() -> Vec<PhysicsCommand> {
    let material = Material {
        friction: Fx::ONE,
        restitution: Fx::ZERO,
    };
    vec![
        body(
            1,
            BodyKind::Static,
            WorldPos::from_units(Fx::ZERO, Fx(-32_768)),
            Velocity::default(),
        ),
        collider(
            1,
            1,
            ColliderShape::Convex(ConvexShape::Aabb {
                half_extents: Vec2Fx::new(Fx::from_int(FLOOR_HALF_WIDTH), Fx(32_768)),
            }),
            material,
        ),
    ]
}

pub(crate) fn physics_config(gravity: i32) -> PhysicsConfig {
    PhysicsConfig {
        gravity: Vec2Fx::new(Fx::ZERO, Fx::from_int(-gravity)),
        ..PhysicsConfig::default()
    }
}

/// A world on `fixed` at `revision`, the config's `physics_revision`.
fn world_from_config(config: PhysicsConfig, revision: u32) -> Result<PhysicsWorld, ConfigError> {
    PhysicsWorld::new(
        Arc::new(FixedFactory::default()),
        BackendId::new("fixed", revision, 1),
        config,
    )
    .map_err(|e| invalid("physics", e))
}

fn world_from(gravity: i32, revision: u32) -> Result<PhysicsWorld, ConfigError> {
    world_from_config(physics_config(gravity), revision)
}

fn apply(world: &mut PhysicsWorld, commands: &[PhysicsCommand]) -> Result<(), ConfigError> {
    world
        .step(commands)
        .map(|_| ())
        .map_err(|e| invalid("physics", e))
}

fn empty_state(config: &PlaygroundConfig, seed: u32, world: PhysicsWorld) -> PlaygroundState {
    PlaygroundState {
        config: config.clone(),
        seed,
        tick: 0,
        world,
        first_contact_tick: None,
        bounce_landed: [false; 5],
        bounce_peak_raw: [0; 5],
        walker_dir: 1,
        walker_max_x_raw: 0,
        trails: Default::default(),
    }
}

fn drop_setup(config: &PlaygroundConfig) -> Vec<PhysicsCommand> {
    let mut commands = floor_commands();
    let material = Material {
        friction: hundredths(config.friction),
        restitution: hundredths(config.bounciness),
    };
    // A gentle drift to the right, so the trail traces each bounce's arc instead of one vertical line.
    commands.push(body(
        2,
        dynamic(1),
        world(-9, 6),
        Velocity {
            linear: Vec2Fx::new(Fx::from_int(5), Fx::ZERO),
            angular: Fx::ZERO,
        },
    ));
    commands.push(collider(
        2,
        2,
        ColliderShape::Convex(ConvexShape::Circle { radius: Fx(32_768) }),
        material,
    ));
    // Side walls at the floor's ends, so the drifting ball bounces back even with gravity off.
    for (id, x) in [(20, DROP_WALL_X), (21, DROP_WALL_X.neg())] {
        commands.push(body(
            id,
            BodyKind::Static,
            WorldPos::from_units(x, DROP_WALL_CENTER_Y),
            Velocity::default(),
        ));
        commands.push(collider(
            id,
            id,
            ColliderShape::Convex(ConvexShape::Aabb {
                half_extents: DROP_WALL_HALF,
            }),
            material,
        ));
    }
    commands
}

fn build_drop(config: &PlaygroundConfig, seed: u32) -> Result<PlaygroundState, ConfigError> {
    let mut world = world_from(config.gravity, config.physics_revision)?;
    apply(&mut world, &drop_setup(config))?;
    Ok(empty_state(config, seed, world))
}

fn bounce_setup(config: &PlaygroundConfig) -> Vec<PhysicsCommand> {
    let mut commands = floor_commands();
    let material = Material {
        friction: Fx(26_214),
        restitution: hundredths(config.bounciness),
    };
    for (index, radius) in BOUNCE_RADII.into_iter().enumerate() {
        let id = 2 + index as u64;
        let x = -4 + index as i32 * 2;
        let y = 5 + index as i32;
        commands.push(body(id, dynamic(1), world(x, y), Velocity::default()));
        commands.push(collider(
            id,
            id,
            ColliderShape::Convex(ConvexShape::Circle { radius: Fx(radius) }),
            material,
        ));
    }
    commands
}

fn slide_setup(config: &PlaygroundConfig) -> Vec<PhysicsCommand> {
    let material = Material {
        friction: hundredths(config.friction),
        restitution: Fx::ZERO,
    };
    let (sin, cos) = sin_cos(SLIDE_ANGLE);
    let center = Vec2Fx::new(Fx(SLIDE_RAMP_CENTER_RAW.0), Fx(SLIDE_RAMP_CENTER_RAW.1));
    let mut commands = vec![
        rotated_body(
            2,
            BodyKind::Static,
            WorldPos::from_units(center.x, center.y),
            SLIDE_ANGLE,
            Velocity::default(),
        ),
        collider(
            2,
            2,
            ColliderShape::Convex(ConvexShape::Box {
                half_extents: Vec2Fx::new(SLIDE_RAMP_HALF, Fx(32_768)),
            }),
            Material {
                friction: Fx::ONE,
                restitution: Fx::ZERO,
            },
        ),
    ];
    for (index, along) in [-4, 0, 4].into_iter().enumerate() {
        let id = 3 + index as u64;
        let local = Vec2Fx::new(Fx::from_int(along), Fx::ONE);
        let offset = rotate(local, sin, cos);
        let at = WorldPos::from_units(center.x.add(offset.x), center.y.add(offset.y));
        commands.push(rotated_body(
            id,
            dynamic_with_ccd(1, true),
            at,
            SLIDE_ANGLE,
            Velocity::default(),
        ));
        commands.push(collider(
            id,
            id,
            ColliderShape::Convex(ConvexShape::Box {
                half_extents: Vec2Fx::new(Fx(32_768), Fx(32_768)),
            }),
            material,
        ));
    }
    let ground = Material {
        friction: Fx::ONE,
        restitution: Fx::ZERO,
    };
    commands.push(body(
        10,
        BodyKind::Static,
        WorldPos::from_units(Fx::ZERO, SLIDE_FLOOR_TOP.sub(Fx(32_768))),
        Velocity::default(),
    ));
    commands.push(collider(
        10,
        10,
        ColliderShape::Convex(ConvexShape::Aabb {
            half_extents: Vec2Fx::new(SLIDE_FLOOR_HALF_WIDTH, Fx(32_768)),
        }),
        ground,
    ));
    commands.push(body(
        11,
        BodyKind::Static,
        WorldPos::from_units(SLIDE_WALL_X, SLIDE_WALL_CENTER_Y),
        Velocity::default(),
    ));
    commands.push(collider(
        11,
        11,
        ColliderShape::Convex(ConvexShape::Aabb {
            half_extents: Vec2Fx::new(Fx(32_768), SLIDE_WALL_HALF_HEIGHT),
        }),
        ground,
    ));
    commands.push(body(
        12,
        BodyKind::Static,
        WorldPos::from_units(SLIDE_RIGHT_WALL_X, SLIDE_WALL_CENTER_Y),
        Velocity::default(),
    ));
    commands.push(collider(
        12,
        12,
        ColliderShape::Convex(ConvexShape::Aabb {
            half_extents: Vec2Fx::new(Fx(32_768), SLIDE_WALL_HALF_HEIGHT),
        }),
        ground,
    ));
    commands
}

fn build_bounce(config: &PlaygroundConfig, seed: u32) -> Result<PlaygroundState, ConfigError> {
    let mut world = world_from(10, config.physics_revision)?;
    apply(&mut world, &bounce_setup(config))?;
    Ok(empty_state(config, seed, world))
}

fn build_slide(config: &PlaygroundConfig, seed: u32) -> Result<PlaygroundState, ConfigError> {
    let mut world = world_from(10, config.physics_revision)?;
    apply(&mut world, &slide_setup(config))?;
    Ok(empty_state(config, seed, world))
}

fn tick_drop(state: &mut PlaygroundState) {
    apply(&mut state.world, &[]).expect("empty playground batch");
    if state.first_contact_tick.is_none()
        && let Some(ball) = state.world.body(BodyId(2))
        && ball.pose.position.local[1] <= Fx::from_int(1)
        && ball.velocity.linear.y >= Fx::ZERO
    {
        state.first_contact_tick = Some(state.tick);
    }
}

fn tick_bounce(state: &mut PlaygroundState) {
    apply(&mut state.world, &[]).expect("empty playground batch");
    for index in 0..BOUNCE_RADII.len() {
        let body = BodyId(2 + index as u64);
        if let Some(ball) = state.world.body(body) {
            if !state.bounce_landed[index] && ball.velocity.linear.y > Fx::ZERO {
                state.bounce_landed[index] = true;
            }
            let y = ball.pose.position.local[1].raw();
            if state.bounce_landed[index] && y > state.bounce_peak_raw[index] {
                state.bounce_peak_raw[index] = y;
            }
        }
    }
}

fn stack_setup() -> Vec<PhysicsCommand> {
    let mut commands = floor_commands();
    let material = Material {
        friction: Fx(39_322),
        restitution: Fx::ZERO,
    };
    let mut id = 2;
    for (row, count) in [(0, 3), (1, 2), (2, 1)] {
        for index in 0..count {
            let x = (2 * index - (count - 1)) * 32_768;
            let y = Fx::from_int(row).add(Fx(32_768));
            commands.push(body(
                id,
                dynamic(1),
                WorldPos::from_units(Fx(x), y),
                Velocity::default(),
            ));
            commands.push(collider(
                id,
                id,
                ColliderShape::Convex(ConvexShape::Box {
                    half_extents: Vec2Fx::new(Fx(32_768), Fx(32_768)),
                }),
                material,
            ));
            id += 1;
        }
    }
    commands.push(body(BALL_ID, dynamic(2), world(-7, 2), Velocity::default()));
    commands.push(collider(
        BALL_ID,
        BALL_ID,
        ColliderShape::Convex(ConvexShape::Circle { radius: Fx(32_768) }),
        Material {
            friction: Fx(26_214),
            restitution: Fx(13_107),
        },
    ));
    let wall = Material {
        friction: Fx::ONE,
        restitution: Fx::ZERO,
    };
    for (wall_id, x) in [(10, STACK_WALL_X), (11, STACK_WALL_X.neg())] {
        commands.push(body(
            wall_id,
            BodyKind::Static,
            WorldPos::from_units(x, STACK_WALL_CENTER_Y),
            Velocity::default(),
        ));
        commands.push(collider(
            wall_id,
            wall_id,
            ColliderShape::Convex(ConvexShape::Aabb {
                half_extents: Vec2Fx::new(STACK_WALL_HALF, STACK_WALL_HALF_HEIGHT),
            }),
            wall,
        ));
    }
    commands.push(body(
        12,
        BodyKind::Static,
        WorldPos::from_units(Fx::ZERO, STACK_CEILING_CENTER_Y),
        Velocity::default(),
    ));
    commands.push(collider(
        12,
        12,
        ColliderShape::Convex(ConvexShape::Aabb {
            half_extents: STACK_CEILING_HALF,
        }),
        wall,
    ));
    commands
}

fn build_stack(config: &PlaygroundConfig, seed: u32) -> Result<PlaygroundState, ConfigError> {
    let mut physics = physics_config(10);
    physics.sleep.linear_threshold = Fx(8_192);
    physics.sleep.angular_threshold = Fx(8_192);
    physics.sleep.consecutive_ticks = 15;
    let mut world = world_from_config(physics, config.physics_revision)?;
    apply(&mut world, &stack_setup())?;
    Ok(empty_state(config, seed, world))
}

pub fn walker_solid() -> Vec<TileCoord> {
    let mut solid = Vec::new();
    for x in -10..=10 {
        solid.push(TileCoord { x, y: 0 });
    }
    solid.push(TileCoord { x: 0, y: 1 });
    solid.sort_unstable_by_key(|tile| (tile.x, tile.y));
    solid
}

fn walker_setup() -> Vec<PhysicsCommand> {
    vec![
        body(
            1,
            BodyKind::Static,
            WorldPos::default(),
            Velocity::default(),
        ),
        collider(
            1,
            1,
            ColliderShape::TileMap {
                bounds: TileRect {
                    min: TileCoord { x: -11, y: 0 },
                    size: [23, 2],
                },
                solid: walker_solid(),
            },
            Material::default(),
        ),
        body(
            WALKER_ID,
            BodyKind::Kinematic,
            world(-7, 0).offset(Vec2Fx::new(Fx::ZERO, Fx(91_878))),
            Velocity::default(),
        ),
        collider(
            WALKER_ID,
            WALKER_ID,
            ColliderShape::Convex(ConvexShape::Circle { radius: Fx(26_214) }),
            Material::default(),
        ),
        rotated_body(
            3,
            BodyKind::Static,
            WorldPos::from_units(Fx(WALK_RAMP_CENTER_RAW.0), Fx(WALK_RAMP_CENTER_RAW.1)),
            WALK_SLOPE_ANGLE,
            Velocity::default(),
        ),
        collider(
            3,
            3,
            ColliderShape::Convex(ConvexShape::Box {
                half_extents: Vec2Fx::new(WALK_RAMP_HALF, Fx(32_768)),
            }),
            Material::default(),
        ),
    ]
}

fn build_walker(config: &PlaygroundConfig, seed: u32) -> Result<PlaygroundState, ConfigError> {
    let mut world = world_from(10, config.physics_revision)?;
    apply(&mut world, &walker_setup())?;
    let mut state = empty_state(config, seed, world);
    state.walker_max_x_raw = absolute_x(
        state
            .world
            .body(BodyId(WALKER_ID))
            .expect("walker body")
            .pose
            .position,
    );
    Ok(state)
}

fn tick_walker(state: &mut PlaygroundState, inputs: &game::Inputs) {
    let Some(body) = state.world.body(BodyId(WALKER_ID)) else {
        return;
    };
    let x = Fx(absolute_x(body.pose.position));
    let steer = inputs.players[0].axis[0];
    let mut direction = if steer > 0 {
        1
    } else if steer < 0 {
        -1
    } else {
        state.walker_dir
    };
    if direction > 0 && x >= Fx::from_int(5) {
        direction = -1;
    } else if direction < 0 && x <= Fx::from_int(-6) {
        direction = 1;
    }
    let max_step = Fx::from_int(state.config.step_height)
        .div(Fx::from_int(10))
        .add(Fx(1_024));
    let request = CharacterMove {
        collider: ColliderId(WALKER_ID),
        delta: Vec2Fx::new(
            Fx::from_int(direction * WALK_SPEED).div(Fx::from_int(TICK_RATE as i32)),
            Fx::from_int(-8).div(Fx::from_int(TICK_RATE as i32)),
        ),
        skin: Fx(128),
        min_ground_dot: Fx(46_341),
        max_step_height: max_step,
        min_step_depth: Fx(8_192),
        snap_down: Fx(8_192),
        drop_through: None,
    };
    let moved = {
        let mut topology = state.world.topology().expect("fixed topology").clone();
        topology
            .commit_pose(state.world.config(), BodyId(WALKER_ID), body.pose)
            .expect("walker pose");
        move_character(state.world.config(), &topology, &request)
            .expect("walker request")
            .moved
    };
    let target = if moved == Vec2Fx::ZERO && direction != 0 {
        body.pose
            .position
            .offset(Vec2Fx::new(Fx(-direction * 1_024), Fx(1_024)))
    } else {
        body.pose.position.offset(moved)
    };
    apply(
        &mut state.world,
        &[PhysicsCommand::SetKinematicTarget(
            BodyId(WALKER_ID),
            Pose {
                position: target,
                rotation: Angle(0),
            },
        )],
    )
    .expect("walker batch");
    state.walker_dir = direction;
    let target_x = absolute_x(target);
    if target_x > state.walker_max_x_raw {
        state.walker_max_x_raw = target_x;
    }
}

fn tick_slide(state: &mut PlaygroundState) {
    apply(&mut state.world, &[]).expect("empty playground batch");
}

fn tick_stack(state: &mut PlaygroundState) {
    let commands = if state.tick == LAUNCH_TICK {
        vec![PhysicsCommand::SetVelocity(
            BodyId(BALL_ID),
            Velocity {
                linear: Vec2Fx::new(Fx::from_int(state.config.ball_speed), Fx::ZERO),
                angular: Fx::ZERO,
            },
        )]
    } else {
        Vec::new()
    };
    apply(&mut state.world, &commands).expect("stack playground batch");
}

pub fn bullet_solid() -> Vec<TileCoord> {
    let mut solid: Vec<TileCoord> = (-10..=10).map(|x| TileCoord { x, y: -1 }).collect();
    solid.extend((0..5).map(|y| TileCoord {
        x: BULLET_WALL_X,
        y,
    }));
    // A wall on the left too, so a ball that rebounds stays in the scene.
    solid.extend((0..5).map(|y| TileCoord { x: -10, y }));
    solid.sort_unstable_by_key(|tile| (tile.x, tile.y));
    solid
}

fn build_bullet(config: &PlaygroundConfig, seed: u32) -> Result<PlaygroundState, ConfigError> {
    let mut world = world_from(config.gravity, config.physics_revision)?;
    apply(
        &mut world,
        &[
            body(
                1,
                BodyKind::Static,
                WorldPos::default(),
                Velocity::default(),
            ),
            collider(
                1,
                1,
                ColliderShape::TileMap {
                    bounds: TileRect {
                        min: TileCoord { x: -10, y: -1 },
                        size: [21, 6],
                    },
                    solid: bullet_solid(),
                },
                Material {
                    friction: Fx(19_661),
                    restitution: Fx::ZERO,
                },
            ),
        ],
    )?;
    Ok(empty_state(config, seed, world))
}

/// Fires the next ball from the left every [`BULLET_EVERY`] ticks, each a little higher than the last.
fn tick_bullet(state: &mut PlaygroundState) {
    let shot = state.tick / BULLET_EVERY;
    let mut commands = Vec::new();
    if state.tick.is_multiple_of(BULLET_EVERY)
        && state.tick > 0
        && (shot as usize) <= BULLET_BALLS.len()
    {
        let id = BULLET_BALLS[shot as usize - 1];
        let height = Fx::ONE.add(Fx(32_768).mul(Fx::from_int(shot as i32 - 1)));
        commands.push(body(
            id,
            dynamic(1),
            WorldPos::from_units(Fx::from_int(-8), height),
            Velocity {
                linear: Vec2Fx::new(Fx::from_int(state.config.ball_speed), Fx::ZERO),
                angular: Fx::ZERO,
            },
        ));
        commands.push(collider(
            id,
            id,
            ColliderShape::Convex(ConvexShape::Circle {
                radius: BULLET_RADIUS,
            }),
            Material {
                friction: Fx(19_661),
                restitution: hundredths(state.config.bounciness).div(Fx::from_int(2)),
            },
        ));
    }
    apply(&mut state.world, &commands).expect("bullet playground batch");
}

pub(crate) fn restart_after(scene: crate::Scene) -> u32 {
    match scene {
        crate::Scene::Drop => 300,
        crate::Scene::Bounce => 600,
        crate::Scene::Slide => 480,
        crate::Scene::Stack => 480,
        crate::Scene::Walker => 600,
        crate::Scene::Bullet => 300,
    }
}

pub(crate) fn build(config: &PlaygroundConfig, seed: u32) -> Result<PlaygroundState, ConfigError> {
    match config.scene {
        crate::Scene::Drop => build_drop(config, seed),
        crate::Scene::Bounce => build_bounce(config, seed),
        crate::Scene::Slide => build_slide(config, seed),
        crate::Scene::Stack => build_stack(config, seed),
        crate::Scene::Walker => build_walker(config, seed),
        crate::Scene::Bullet => build_bullet(config, seed),
    }
}

pub(crate) fn tick(state: &mut PlaygroundState, inputs: &game::Inputs, _ctx: &mut game::TickCtx) {
    match state.config.scene {
        crate::Scene::Drop => tick_drop(state),
        crate::Scene::Bounce => tick_bounce(state),
        crate::Scene::Slide => tick_slide(state),
        crate::Scene::Stack => tick_stack(state),
        crate::Scene::Walker => tick_walker(state, inputs),
        crate::Scene::Bullet => tick_bullet(state),
    }
}
