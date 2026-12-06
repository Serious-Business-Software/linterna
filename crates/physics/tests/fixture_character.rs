//! The character scene's scripted tape has a 45 degree slope, a half-unit step, a one-way platform
//! and a kinematic mover. Real sweep thresholds belong to the character lane noted in its TODO.

use physics::fixture::*;
use physics::*;
use std::sync::Arc;

fn world(spec: &SceneSpec) -> PhysicsWorld {
    let factory = Arc::new(scripted_factory(spec).unwrap());
    PhysicsWorld::new(factory, spec.scene.backend_id(), PhysicsConfig::default()).unwrap()
}

#[test]
fn the_character_scene_has_a_slope_a_step_and_a_one_way_platform() {
    let spec = scene(SceneName::Character);
    let setup = commands(spec, 0);
    assert!(setup.iter().any(|command| matches!(
        command,
        PhysicsCommand::InsertCollider(
            ColliderId(2),
            ColliderDef {
                shape: ColliderShape::Convex(ConvexShape::Polygon { vertices }),
                ..
            }
        ) if vertices.len() == 3
            && vertices[1].x == vertices[2].y
            && vertices[1].y == vertices[2].x
    )));
    assert!(setup.iter().any(|command| matches!(
        command,
        PhysicsCommand::InsertCollider(
            ColliderId(3),
            ColliderDef {
                shape: ColliderShape::Convex(ConvexShape::Box { half_extents }),
                ..
            }
        ) if half_extents.y == Fx(16_384) && STEP_HEIGHT == Fx(32_768)
    )));
    assert!(setup.iter().any(|command| matches!(
        command,
        PhysicsCommand::InsertCollider(
            ColliderId(4),
            ColliderDef {
                kind: ColliderKind::OneWay { local_normal },
                ..
            }
        ) if *local_normal == Vec2Fx::new(Fx::ZERO, Fx::ONE)
    )));
    assert!(setup.iter().any(|command| matches!(
        command,
        PhysicsCommand::InsertBody(
            BodyId(6),
            BodyDef {
                kind: BodyKind::Kinematic,
                ..
            }
        )
    )));
}

#[test]
fn the_character_scene_keeps_its_thresholds_and_moves_each_tick() {
    let spec = scene(SceneName::Character);
    let mut world = world(spec);
    let mut moved = Vec::new();
    let mut edges = Vec::new();
    for tick in 0..spec.ticks {
        let batch = commands(spec, tick);
        if tick > 0 {
            assert_eq!(
                batch,
                [PhysicsCommand::MoveCharacter(CharacterMove {
                    collider: ColliderId(6),
                    delta: Vec2Fx::new(Fx(8_192), Fx::ZERO),
                    skin: Fx(1),
                    min_ground_dot: GROUND_DOT_45,
                    max_step_height: STEP_HEIGHT,
                    min_step_depth: Fx(16_384),
                    snap_down: Fx(8_192),
                    drop_through: None,
                })]
            );
        }
        let result = world.step(&batch).unwrap();
        moved.extend(result.characters);
        edges.extend(result.sensors.iter().map(|event| event.edge));
    }
    assert_eq!(moved.len(), spec.ticks as usize);
    assert!(moved.iter().all(|result| result.ground.is_some()));
    assert_eq!(edges, [SensorEdge::Enter, SensorEdge::Exit]);
}
