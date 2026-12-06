//! The stack scene's scripted tape commits the full 20-box setup, settles and sleeps within three
//! seconds, and keeps its sensor edges in order.

use physics::fixture::*;
use physics::*;
use std::sync::Arc;

fn world(spec: &SceneSpec) -> PhysicsWorld {
    let factory = Arc::new(scripted_factory(spec).unwrap());
    PhysicsWorld::new(factory, spec.scene.backend_id(), PhysicsConfig::default()).unwrap()
}

#[test]
fn the_stack_scene_commits_twenty_boxes_and_a_ground_sensor() {
    let spec = scene(SceneName::Stack);
    let mut world = world(spec);
    world.step(&commands(spec, 0)).unwrap();
    let topology = world.topology().unwrap();
    assert_eq!(
        topology.high_water(),
        [u64::from(STACK_BOXES) + 1, u64::from(STACK_BOXES) + 2, 0]
    );
    assert_eq!(
        world.body(BodyId(1)).unwrap().pose.position,
        WorldPos::default()
    );
    let top = u64::from(STACK_BOXES) + 1;
    let top_body = world.body(BodyId(top)).unwrap();
    assert_eq!(
        top_body.pose.position,
        WorldPos::from_units(Fx::ZERO, Fx::from_int(STACK_BOXES as i32))
    );
}

#[test]
fn the_stack_scene_sleeps_inside_three_seconds_and_keeps_its_edges() {
    let spec = scene(SceneName::Stack);
    assert_eq!(spec.ticks, STACK_TICKS);
    let mut world = world(spec);
    let mut edges = Vec::new();
    for tick in 0..spec.ticks {
        let result = world.step(&commands(spec, tick)).unwrap();
        assert_eq!(result.tick, u64::from(tick) + 1);
        edges.extend(result.sensors.iter().map(|event| event.edge));
        if tick + 1 < STACK_SLEEP_TICK {
            assert!(!world.body(BodyId(2)).unwrap().sleeping);
        }
    }
    assert_eq!(edges, [SensorEdge::Enter, SensorEdge::Exit]);
    for id in 2..=u64::from(STACK_BOXES) + 1 {
        assert!(world.body(BodyId(id)).unwrap().sleeping);
    }
    for extra in 0..3 {
        let result = world.step(&[]).unwrap();
        assert_eq!(result.tick, u64::from(spec.ticks) + 1 + extra);
    }
}
