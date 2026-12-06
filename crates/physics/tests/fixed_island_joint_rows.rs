//! A sleeping jointed island still reports its joint rows as sleeping work.

use physics::*;
use std::sync::Arc;

const TICKS: u64 = 600;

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

fn hanging_joint() -> Vec<PhysicsCommand> {
    vec![
        body(1, BodyKind::Static, pose(0, 0)),
        body(
            2,
            BodyKind::Dynamic {
                mass: Fx::ONE,
                inertia: Fx::ONE,
                ccd: false,
                can_sleep: true,
            },
            pose(0, -1),
        ),
        circle(2),
        PhysicsCommand::InsertJoint(
            JointId(1),
            JointDef {
                bodies: [BodyId(1), BodyId(2)],
                anchors: [Vec2Fx::ZERO, Vec2Fx::new(Fx::ZERO, Fx::ONE)],
                collide_connected: false,
                kind: JointKind::Revolute,
            },
        ),
    ]
}

#[test]
fn a_sleeping_revolute_island_reports_its_two_rows_as_sleeping() {
    let mut world = world();
    world.step(&hanging_joint()).unwrap();
    let mut slept = false;
    for _ in 0..TICKS {
        world.step(&[]).unwrap();
        if world.body(BodyId(2)).unwrap().sleeping {
            slept = true;
            break;
        }
    }
    assert!(slept, "the hanging body never slept");
    let result = world.step(&[]).unwrap();
    assert_eq!(result.solver.awake_rows, 0);
    assert_eq!(result.solver.solved_rows, 0);
    assert!(
        result.solver.sleeping_rows >= 2,
        "joint rows were not counted as sleeping"
    );
}
