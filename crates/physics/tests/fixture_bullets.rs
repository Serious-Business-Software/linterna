//! The bullet scene's scripted tape has one-unit tile walls and four CCD bullets moving two world
//! units per tick. Real no-tunnelling bounds belong to the solver lane in the scene TODO.

use physics::fixture::*;
use physics::*;
use std::sync::Arc;

#[test]
fn the_bullet_scene_steps_two_units_per_tick_into_one_unit_walls() {
    let spec = scene(SceneName::Bullets);
    let setup = commands(spec, 0);
    assert!(setup.iter().any(|command| matches!(
        command,
        PhysicsCommand::InsertCollider(
            ColliderId(1),
            ColliderDef {
                shape: ColliderShape::TileMap {
                    bounds: TileRect {
                        min: TileCoord { x: 4, y: -4 },
                        size: [1, 8]
                    },
                    solid,
                },
                ..
            }
        ) if solid.len() == 8
    )));
    let factory = Arc::new(scripted_factory(spec).unwrap());
    let mut world =
        PhysicsWorld::new(factory, spec.scene.backend_id(), PhysicsConfig::default()).unwrap();
    world.step(&setup).unwrap();
    for id in 2..=5 {
        let bullet = world.body(BodyId(id)).unwrap();
        assert_eq!(
            bullet.velocity.linear.x,
            Fx::from_int(BULLET_UNITS_PER_TICK * 60)
        );
        assert_eq!(bullet.velocity.linear.y, Fx::ZERO);
    }
    assert_eq!(
        world.body(BodyId(1)).unwrap().pose.position,
        WorldPos::default()
    );
}

#[test]
fn the_bullet_scene_reports_a_clamped_ccd_mover() {
    let spec = scene(SceneName::Bullets);
    let factory = Arc::new(scripted_factory(spec).unwrap());
    let mut world =
        PhysicsWorld::new(factory, spec.scene.backend_id(), PhysicsConfig::default()).unwrap();
    let mut clamped = Vec::new();
    for tick in 0..spec.ticks {
        let result = world.step(&commands(spec, tick)).unwrap();
        assert_eq!(result.tick, u64::from(tick) + 1);
        clamped.extend(result.ccd_clamped);
    }
    assert_eq!(clamped, [BodyId(2)]);
}
