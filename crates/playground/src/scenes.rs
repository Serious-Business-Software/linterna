//! Scene setup and per-tick physics commands.

use crate::{PlaygroundConfig, PlaygroundState, invalid};
use fixed::{Fx, Vec2Fx, WorldPos};
use game::ConfigError;
use physics::*;
use std::sync::Arc;

pub(crate) const FLOOR_HALF_WIDTH: i32 = 12;
pub(crate) const BOUNCE_RADII: [i32; 5] = [26_214, 32_768, 39_322, 45_875, 52_429];
pub(crate) const SLIDE_ANGLE: Angle = Angle(238_609_294);
pub(crate) const STACK_SIZE: u64 = 6;
pub(crate) const STACK_X: i32 = 0;
pub(crate) const BALL_ID: u64 = 8;
pub(crate) const LAUNCH_TICK: u32 = 120;

pub(crate) fn world(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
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
    BodyKind::Dynamic {
        mass: Fx::from_int(mass),
        inertia: Fx::from_int(mass),
        ccd: false,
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

fn world_from(gravity: i32) -> Result<PhysicsWorld, ConfigError> {
    PhysicsWorld::new(
        Arc::new(FixedFactory::default()),
        fixed_backend_id(),
        physics_config(gravity),
    )
    .map_err(|e| invalid("physics", e))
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
    }
}

fn drop_setup(config: &PlaygroundConfig) -> Vec<PhysicsCommand> {
    let mut commands = floor_commands();
    let material = Material {
        friction: hundredths(config.friction),
        restitution: hundredths(config.bounciness),
    };
    commands.push(body(2, dynamic(1), world(0, 6), Velocity::default()));
    commands.push(collider(
        2,
        2,
        ColliderShape::Convex(ConvexShape::Circle { radius: Fx(32_768) }),
        material,
    ));
    commands
}

fn build_drop(config: &PlaygroundConfig, seed: u32) -> Result<PlaygroundState, ConfigError> {
    let mut world = world_from(config.gravity)?;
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
    let center = Vec2Fx::new(Fx::ZERO, Fx::from_int(1));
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
                half_extents: Vec2Fx::new(Fx::from_int(9), Fx(32_768)),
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
            dynamic(1),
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
    commands
}

fn build_bounce(config: &PlaygroundConfig, seed: u32) -> Result<PlaygroundState, ConfigError> {
    let mut world = world_from(10)?;
    apply(&mut world, &bounce_setup(config))?;
    Ok(empty_state(config, seed, world))
}

fn build_slide(config: &PlaygroundConfig, seed: u32) -> Result<PlaygroundState, ConfigError> {
    let mut world = world_from(10)?;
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
    for index in 0..STACK_SIZE {
        let id = 2 + index;
        let y = index as i32;
        commands.push(body(
            id,
            dynamic(1),
            WorldPos::from_units(Fx::from_int(STACK_X), Fx::from_int(y).add(Fx(32_768))),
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
    commands.push(body(BALL_ID, dynamic(2), world(-8, 2), Velocity::default()));
    commands.push(collider(
        BALL_ID,
        BALL_ID,
        ColliderShape::Convex(ConvexShape::Circle { radius: Fx(32_768) }),
        Material {
            friction: Fx(26_214),
            restitution: Fx(13_107),
        },
    ));
    commands
}

fn build_stack(config: &PlaygroundConfig, seed: u32) -> Result<PlaygroundState, ConfigError> {
    let mut world = world_from(10)?;
    apply(&mut world, &stack_setup())?;
    Ok(empty_state(config, seed, world))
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

pub(crate) fn restart_after(scene: crate::Scene) -> u32 {
    match scene {
        crate::Scene::Drop => 300,
        crate::Scene::Bounce => 600,
        crate::Scene::Slide => 480,
        crate::Scene::Stack => 480,
        _ => 600,
    }
}

pub(crate) fn build(config: &PlaygroundConfig, seed: u32) -> Result<PlaygroundState, ConfigError> {
    match config.scene {
        crate::Scene::Drop => build_drop(config, seed),
        crate::Scene::Bounce => build_bounce(config, seed),
        crate::Scene::Slide => build_slide(config, seed),
        crate::Scene::Stack => build_stack(config, seed),
        _ => Err(invalid("scene", "this scene is not built yet")),
    }
}

pub(crate) fn tick(state: &mut PlaygroundState, _inputs: &game::Inputs, _ctx: &mut game::TickCtx) {
    match state.config.scene {
        crate::Scene::Drop => tick_drop(state),
        crate::Scene::Bounce => tick_bounce(state),
        crate::Scene::Slide => tick_slide(state),
        crate::Scene::Stack => tick_stack(state),
        _ => {}
    }
}
