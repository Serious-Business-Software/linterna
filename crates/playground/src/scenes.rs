//! Scene setup and per-tick physics commands.

use crate::{PlaygroundConfig, PlaygroundState, invalid};
use fixed::{Fx, Vec2Fx, WorldPos};
use game::ConfigError;
use physics::*;
use std::sync::Arc;

pub(crate) const FLOOR_HALF_WIDTH: i32 = 12;
pub(crate) fn world(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

pub(crate) fn hundredths(n: i32) -> Fx {
    Fx::from_int(n).div(Fx::from_int(100))
}

pub(crate) fn body(id: u64, kind: BodyKind, at: WorldPos, velocity: Velocity) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind,
            pose: Pose {
                position: at,
                rotation: Angle(0),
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

pub(crate) fn restart_after(scene: crate::Scene) -> u32 {
    match scene {
        crate::Scene::Drop => 300,
        _ => 600,
    }
}

pub(crate) fn build(config: &PlaygroundConfig, seed: u32) -> Result<PlaygroundState, ConfigError> {
    match config.scene {
        crate::Scene::Drop => build_drop(config, seed),
        _ => Err(invalid("scene", "this scene is not built yet")),
    }
}

pub(crate) fn tick(state: &mut PlaygroundState, _inputs: &game::Inputs, _ctx: &mut game::TickCtx) {
    if state.config.scene == crate::Scene::Drop {
        tick_drop(state);
    }
}
