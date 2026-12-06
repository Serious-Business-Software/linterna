//! Sleeping boxes form their own islands and add no solved rows.

use physics::*;
use std::sync::Arc;

const STACK: u64 = 10;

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

fn pose(x: i32, y: i32) -> Pose {
    Pose {
        position: WorldPos::from_units(Fx::from_int(x), Fx::from_int(y)),
        ..Pose::default()
    }
}

fn stack(height: u64) -> Vec<PhysicsCommand> {
    let half = Fx::ONE.div(Fx::from_int(2));
    let mut commands = vec![
        body(1, BodyKind::Static, pose(0, -1)),
        PhysicsCommand::InsertCollider(
            ColliderId(1),
            ColliderDef {
                body: BodyId(1),
                local_pose: LocalPose::default(),
                shape: ColliderShape::Convex(ConvexShape::Aabb {
                    half_extents: Vec2Fx::new(Fx::from_int(8), half),
                }),
                filter: CollisionFilter::ALL,
                material: Material::default(),
                kind: ColliderKind::Solid,
            },
        ),
    ];
    for id in 2..=height + 1 {
        commands.push(body(
            id,
            BodyKind::Dynamic {
                mass: Fx::ONE,
                inertia: Fx::ONE,
                ccd: false,
                can_sleep: true,
            },
            pose(0, id as i32 - 2),
        ));
        commands.push(PhysicsCommand::InsertCollider(
            ColliderId(id),
            ColliderDef {
                body: BodyId(id),
                local_pose: LocalPose::default(),
                shape: ColliderShape::Convex(ConvexShape::Box {
                    half_extents: Vec2Fx::new(half, half),
                }),
                filter: CollisionFilter::ALL,
                material: Material::default(),
                kind: ColliderKind::Solid,
            },
        ));
    }
    commands
}

#[test]
fn a_sleeping_stack_reports_sleeping_rows_and_no_solved_rows() {
    let mut world = world();
    world.step(&stack(STACK)).unwrap();
    let mut slept = false;
    for _ in 0..600 {
        world.step(&[]).unwrap();
        if (2..=STACK + 1).all(|id| world.body(BodyId(id)).unwrap().sleeping) {
            slept = true;
            break;
        }
    }
    assert!(slept, "the stack never slept");
    let result = world.step(&[]).unwrap();
    assert!(result.solver.sleeping_rows > 0);
    assert_eq!(result.solver.solved_rows, 0);
    assert_eq!(result.solver.awake_rows, 0);
}
