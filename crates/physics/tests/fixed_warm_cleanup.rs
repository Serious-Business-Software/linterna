//! Warm rows for removed topology never leak into a checkpoint.

use physics::*;
use std::sync::Arc;

fn world() -> PhysicsWorld {
    PhysicsWorld::new(
        Arc::new(FixedFactory::default()),
        fixed_backend_id(),
        PhysicsConfig::default(),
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

#[test]
fn removing_a_warmed_joint_keeps_its_checkpoint_restorable() {
    let mut original = world();
    original
        .step(&[
            body(1, BodyKind::Static, pose(0, 0)),
            body(
                2,
                BodyKind::Dynamic {
                    mass: Fx::ONE,
                    inertia: Fx::ONE,
                    ccd: false,
                    can_sleep: true,
                },
                pose(1, 0),
            ),
            PhysicsCommand::InsertJoint(
                JointId(1),
                JointDef {
                    bodies: [BodyId(1), BodyId(2)],
                    anchors: [Vec2Fx::new(Fx::ONE, Fx::ZERO), Vec2Fx::ZERO],
                    collide_connected: false,
                    kind: JointKind::Revolute,
                },
            ),
        ])
        .unwrap();
    for _ in 0..10 {
        original.step(&[]).unwrap();
    }
    original
        .step(&[PhysicsCommand::RemoveJoint(JointId(1))])
        .unwrap();
    let checkpoint = original.checkpoint();
    let mut restored = world();
    restored.restore(&checkpoint).unwrap();
    assert_eq!(restored.state_hash(), original.state_hash());
}
