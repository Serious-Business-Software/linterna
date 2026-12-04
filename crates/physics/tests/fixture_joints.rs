//! The joint scene's scripted tape has ten chained links and a heavier load on eleven revolute
//! joints. The solver TODO in the scene config owns real constraint error bounds.

use physics::fixture::*;
use physics::*;
use std::sync::Arc;

#[test]
fn the_joint_scene_hangs_a_load_from_ten_revolute_links() {
    let spec = scene(SceneName::Joints);
    let factory = Arc::new(scripted_factory(spec).unwrap());
    let mut world =
        PhysicsWorld::new(factory, spec.scene.backend_id(), PhysicsConfig::default()).unwrap();
    world.step(&commands(spec, 0)).unwrap();
    let topology = world.topology().unwrap();
    assert_eq!(
        topology.high_water(),
        [
            u64::from(CHAIN_LINKS) + 2,
            u64::from(CHAIN_LINKS) + 2,
            u64::from(CHAIN_LINKS) + 1
        ]
    );
    for id in 1..=u64::from(CHAIN_LINKS) + 1 {
        let joint = topology.joint(JointId(id)).unwrap();
        assert_eq!(joint.kind, JointKind::Revolute);
        assert_eq!(joint.bodies, [BodyId(id), BodyId(id + 1)]);
        assert!(!joint.collide_connected);
    }
    let load = u64::from(CHAIN_LINKS) + 2;
    assert_eq!(
        world.body(BodyId(load)).unwrap().pose.position,
        WorldPos::from_units(Fx::from_int(11), Fx::from_int(5))
    );
    assert_eq!(
        world.body(BodyId(1)).unwrap().pose.position,
        WorldPos::from_units(Fx::ZERO, Fx::from_int(5))
    );
}

#[test]
fn the_joint_scene_runs_its_full_horizon_without_new_commands() {
    let spec = scene(SceneName::Joints);
    let factory = Arc::new(scripted_factory(spec).unwrap());
    let mut world =
        PhysicsWorld::new(factory, spec.scene.backend_id(), PhysicsConfig::default()).unwrap();
    for tick in 0..spec.ticks {
        let result = world.step(&commands(spec, tick)).unwrap();
        assert_eq!(result.tick, u64::from(tick) + 1);
        assert!(result.sensors.is_empty());
    }
    assert_eq!(world.tick(), u64::from(spec.ticks));
}
