//! Shared scene helpers and the physics world construction.

use crate::{PlaygroundConfig, PlaygroundState, invalid};
use fixed::{Fx, Vec2Fx, WorldPos};
use game::ConfigError;
use physics::*;
use std::sync::Arc;

pub(crate) const FLOOR_HALF_WIDTH: i32 = 12;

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

fn apply(world: &mut PhysicsWorld, commands: &[PhysicsCommand]) -> Result<(), ConfigError> {
    world
        .step(commands)
        .map(|_| ())
        .map_err(|e| invalid("physics", e))
}

pub(crate) fn restart_after(_scene: crate::Scene) -> u32 {
    600
}

pub(crate) fn build(config: &PlaygroundConfig, seed: u32) -> Result<PlaygroundState, ConfigError> {
    let mut world = PhysicsWorld::new(
        Arc::new(FixedFactory::default()),
        fixed_backend_id(),
        physics_config(10),
    )
    .map_err(|e| invalid("physics", e))?;
    apply(&mut world, &floor_commands())?;
    Ok(PlaygroundState {
        config: config.clone(),
        seed,
        tick: 0,
        world,
        first_contact_tick: None,
    })
}

pub(crate) fn tick(_state: &mut PlaygroundState, _inputs: &game::Inputs, _ctx: &mut game::TickCtx) {
}
