//! Solver work is bounded by the configured iterations and awake constraint rows.

use physics::*;
use std::sync::Arc;

const LINKS: u64 = 10;
const BOXES: u64 = 40;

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

fn dynamic(can_sleep: bool) -> BodyKind {
    BodyKind::Dynamic {
        mass: Fx::ONE,
        inertia: Fx::ONE,
        ccd: false,
        can_sleep,
    }
}

fn collider(id: u64, shape: ConvexShape) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(id),
            local_pose: LocalPose::default(),
            shape: ColliderShape::Convex(shape),
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind: ColliderKind::Solid,
        },
    )
}

fn box_shape() -> ConvexShape {
    let half = Fx::ONE.div(Fx::from_int(2));
    ConvexShape::Box {
        half_extents: Vec2Fx::new(half, half),
    }
}

fn setup(with_boxes: bool) -> Vec<PhysicsCommand> {
    let mut commands = vec![body(1, BodyKind::Static, pose(0, 0))];
    for link in 1..=LINKS {
        commands.push(body(link + 1, dynamic(false), pose(0, -(link as i32))));
        commands.push(collider(
            link + 1,
            ConvexShape::Circle {
                radius: Fx::ONE.div(Fx::from_int(2)),
            },
        ));
        commands.push(PhysicsCommand::InsertJoint(
            JointId(link),
            JointDef {
                bodies: [BodyId(link), BodyId(link + 1)],
                anchors: [Vec2Fx::ZERO, Vec2Fx::new(Fx::ZERO, Fx::ONE)],
                collide_connected: false,
                kind: JointKind::Revolute,
            },
        ));
    }
    if with_boxes {
        let floor = LINKS + 2;
        commands.push(body(floor, BodyKind::Static, pose(0, 19)));
        commands.push(collider(
            floor,
            ConvexShape::Aabb {
                half_extents: Vec2Fx::new(Fx::from_int(80), Fx::ONE.div(Fx::from_int(2))),
            },
        ));
        for index in 0..BOXES {
            let id = floor + 1 + index;
            commands.push(body(id, dynamic(true), pose(index as i32 * 2 - 40, 20)));
            commands.push(collider(id, box_shape()));
        }
    }
    commands
}

fn settle_with_boxes() -> PhysicsWorld {
    let mut world = world();
    world.step(&setup(true)).unwrap();
    for _ in 0..600 {
        world.step(&[]).unwrap();
        let floor = LINKS + 2;
        if (floor + 1..=floor + BOXES).all(|id| world.body(BodyId(id)).unwrap().sleeping) {
            return world;
        }
    }
    panic!("the forty boxes never slept");
}

#[test]
fn one_tick_solves_no_more_than_the_iteration_budget_times_awake_rows() {
    let config = PhysicsConfig::default();
    let mut baseline = world();
    baseline.step(&setup(false)).unwrap();
    for _ in 0..30 {
        baseline.step(&[]).unwrap();
    }
    let alone = baseline.step(&[]).unwrap();

    let mut with_boxes = settle_with_boxes();
    let crowded = with_boxes.step(&[]).unwrap();

    let budget = u64::from(config.solver.iterations + config.solver.position_iterations);
    assert!(alone.solver.awake_rows > 0);
    assert!(u64::from(alone.solver.solved_rows) <= budget * u64::from(alone.solver.awake_rows));
    assert!(u64::from(crowded.solver.solved_rows) <= budget * u64::from(crowded.solver.awake_rows));
    assert_eq!(
        crowded.solver.solved_rows, alone.solver.solved_rows,
        "the sleeping boxes added solver work"
    );
    assert!(
        crowded.solver.sleeping_rows > alone.solver.sleeping_rows,
        "the sleeping boxes added no sleeping rows"
    );
    assert!(
        (LINKS + 3..=LINKS + 2 + BOXES).all(|id| with_boxes.body(BodyId(id)).unwrap().sleeping)
    );
}
