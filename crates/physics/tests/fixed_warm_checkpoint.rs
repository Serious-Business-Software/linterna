//! Warm-start rows and iteration settings survive a checkpoint exactly.

use physics::*;
use std::sync::Arc;

const LINKS: u64 = 10;

fn world(config: PhysicsConfig) -> PhysicsWorld {
    PhysicsWorld::new(
        Arc::new(FixedFactory::default()),
        fixed_backend_id(),
        config,
    )
    .unwrap()
}

fn pose(x: i32, y: i32) -> Pose {
    Pose {
        position: WorldPos::from_units(Fx::from_int(x), Fx::from_int(y)),
        ..Pose::default()
    }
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

fn dynamic(can_sleep: bool) -> BodyKind {
    BodyKind::Dynamic {
        mass: Fx::ONE,
        inertia: Fx::ONE,
        ccd: false,
        can_sleep,
    }
}

fn circle(id: u64) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(id),
            local_pose: LocalPose::default(),
            shape: ColliderShape::Convex(ConvexShape::Circle {
                radius: Fx::ONE.div(Fx::from_int(2)),
            }),
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind: ColliderKind::Solid,
        },
    )
}

fn setup() -> Vec<PhysicsCommand> {
    let mut commands = vec![body(1, BodyKind::Static, pose(0, 0))];
    for link in 1..=LINKS {
        let id = link + 1;
        commands.push(body(id, dynamic(false), pose(0, -(link as i32))));
        commands.push(circle(id));
        commands.push(PhysicsCommand::InsertJoint(
            JointId(link),
            JointDef {
                bodies: [BodyId(link), BodyId(id)],
                anchors: [Vec2Fx::ZERO, Vec2Fx::new(Fx::ZERO, Fx::ONE)],
                collide_connected: false,
                kind: JointKind::Revolute,
            },
        ));
    }
    let floor = LINKS + 2;
    commands.push(body(floor, BodyKind::Static, pose(0, -7)));
    commands.push(PhysicsCommand::InsertCollider(
        ColliderId(floor),
        ColliderDef {
            body: BodyId(floor),
            local_pose: LocalPose::default(),
            shape: ColliderShape::Convex(ConvexShape::Aabb {
                half_extents: Vec2Fx::new(Fx::from_int(4), Fx::ONE.div(Fx::from_int(2))),
            }),
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind: ColliderKind::Solid,
        },
    ));
    commands
}

#[test]
fn a_mid_swing_checkpoint_restores_joint_and_contact_warm_rows_for_120_ticks() {
    let config = PhysicsConfig::default();
    let mut original = world(config.clone());
    original.step(&setup()).unwrap();
    for _ in 0..30 {
        original.step(&[]).unwrap();
    }
    let checkpoint = original.checkpoint();
    let mut restored = world(config);
    restored.restore(&checkpoint).unwrap();
    assert_eq!(restored.state_hash(), original.state_hash());
    let (joint_rows, contact_rows) = restored.warm_row_counts();
    assert!(joint_rows > 0, "the restore lost every joint warm row");
    assert!(contact_rows > 0, "the restore lost every contact warm row");
    for tick in 0..120 {
        original.step(&[]).unwrap();
        restored.step(&[]).unwrap();
        assert_eq!(
            original.state_hash(),
            restored.state_hash(),
            "hash differs at continuation tick {tick}"
        );
    }
}

#[test]
fn position_iterations_are_part_of_the_restored_state() {
    let config = PhysicsConfig::default();
    let mut original = world(config.clone());
    original.step(&setup()).unwrap();
    for _ in 0..10 {
        original.step(&[]).unwrap();
    }
    let checkpoint = original.checkpoint();
    let mut changed = config;
    changed.solver.position_iterations += 1;
    let mut other = world(changed);
    assert!(other.restore(&checkpoint).is_err());
    assert!(original.restore(&checkpoint).is_ok());
}
