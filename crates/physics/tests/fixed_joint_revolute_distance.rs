//! Revolute and distance joints in the fixed solver keep their anchors together over a long swing.

use physics::*;
use std::sync::Arc;

const DRIFT: i32 = 655;

fn world() -> PhysicsWorld {
    PhysicsWorld::new(
        Arc::new(FixedFactory::default()),
        fixed_backend_id(),
        PhysicsConfig::default(),
    )
    .unwrap()
}

fn body(id: u64, kind: BodyKind, at: Pose) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind,
            pose: at,
            velocity: Velocity::default(),
        },
    )
}

fn dynamic() -> BodyKind {
    BodyKind::Dynamic {
        mass: Fx::ONE,
        inertia: Fx::ONE,
        ccd: false,
        can_sleep: false,
    }
}

fn pose(x: i32, y: i32) -> Pose {
    Pose {
        position: WorldPos::from_units(Fx::from_int(x), Fx::from_int(y)),
        ..Pose::default()
    }
}

fn anchor(world: &PhysicsWorld, id: u64, local: Vec2Fx) -> Vec2Fx {
    let state = world.body(BodyId(id)).unwrap();
    let [x, y] = PhysicsConfig::default()
        .relative_raw(state.pose.position)
        .unwrap();
    let (sin, cos) = sin_cos(state.pose.rotation);
    Vec2Fx::new(Fx(x as i32), Fx(y as i32)).add(rotate(local, sin, cos))
}

fn joint(id: u64, kind: JointKind, anchors: [Vec2Fx; 2]) -> PhysicsCommand {
    PhysicsCommand::InsertJoint(
        JointId(id),
        JointDef {
            bodies: [BodyId(1), BodyId(2)],
            anchors,
            collide_connected: false,
            kind,
        },
    )
}

#[test]
fn a_pendulum_keeps_its_anchor_and_swings_more_than_thirty_degrees() {
    let mut world = world();
    world
        .step(&[
            body(1, BodyKind::Static, pose(0, 0)),
            body(2, dynamic(), pose(1, 0)),
            joint(
                1,
                JointKind::Revolute,
                [Vec2Fx::ZERO, Vec2Fx::new(Fx::ONE.neg(), Fx::ZERO)],
            ),
        ])
        .unwrap();
    let start = world.body(BodyId(2)).unwrap().pose.rotation;
    let mut max_turn = 0;
    for _ in 0..600 {
        world.step(&[]).unwrap();
        let error = anchor(&world, 2, Vec2Fx::new(Fx::ONE.neg(), Fx::ZERO)).sub(anchor(
            &world,
            1,
            Vec2Fx::ZERO,
        ));
        assert!(
            error.length_raw() <= DRIFT as u32,
            "pendulum anchor error is {} raw units",
            error.length_raw()
        );
        let angle = world.body(BodyId(2)).unwrap().pose.rotation;
        let turn = angle.0.wrapping_sub(start.0) as i32;
        max_turn = max_turn.max(turn.abs());
    }
    assert!(max_turn > (1 << 30) / 3);
}

#[test]
fn a_distance_joint_keeps_its_length_while_swinging() {
    let mut world = world();
    world
        .step(&[
            body(1, BodyKind::Static, pose(0, 0)),
            body(2, dynamic(), pose(1, 0)),
            joint(
                1,
                JointKind::Distance { length: Fx::ONE },
                [Vec2Fx::ZERO, Vec2Fx::ZERO],
            ),
        ])
        .unwrap();
    for _ in 0..600 {
        world.step(&[]).unwrap();
        let delta = anchor(&world, 2, Vec2Fx::ZERO).sub(anchor(&world, 1, Vec2Fx::ZERO));
        let error = (delta.length_raw() as i32 - Fx::ONE.raw()).abs();
        assert!(
            error <= DRIFT,
            "distance error is {error} raw units at length {}",
            delta.length_raw()
        );
    }
}
