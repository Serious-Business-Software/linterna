//! Solver iteration settings and per-tick work stats are visible and bounded.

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

#[test]
fn a_resting_box_reports_awake_and_solved_rows_within_the_configured_passes() {
    assert_eq!(SolverStats::default().solved_rows, 0);
    let config = PhysicsConfig::default();
    assert!(config.validate().is_ok());
    assert_eq!(config.solver.position_iterations, 4);

    let mut world = world();
    let half = Fx::ONE.div(Fx::from_int(2));
    world
        .step(&[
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
            body(
                2,
                BodyKind::Dynamic {
                    mass: Fx::ONE,
                    inertia: Fx::ONE,
                    ccd: false,
                    can_sleep: false,
                },
                pose(0, 0),
            ),
            PhysicsCommand::InsertCollider(
                ColliderId(2),
                ColliderDef {
                    body: BodyId(2),
                    local_pose: LocalPose::default(),
                    shape: ColliderShape::Convex(ConvexShape::Box {
                        half_extents: Vec2Fx::new(half, half),
                    }),
                    filter: CollisionFilter::ALL,
                    material: Material::default(),
                    kind: ColliderKind::Solid,
                },
            ),
        ])
        .unwrap();
    let mut result = TickResult::default();
    for _ in 0..30 {
        result = world.step(&[]).unwrap();
    }
    assert!(result.solver.awake_rows > 0);
    assert!(result.solver.solved_rows > 0);
    assert!(
        u64::from(result.solver.solved_rows)
            <= u64::from(
                config
                    .solver
                    .iterations
                    .saturating_mul(2)
                    .saturating_add(config.solver.position_iterations),
            ) * u64::from(result.solver.awake_rows)
    );
}
