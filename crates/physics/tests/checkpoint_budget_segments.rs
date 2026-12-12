//! The fixed backend's checkpoint byte count is exact for edge and chain colliders and for
//! `Segment` warm rows (shapes and maps contract, fixed rule 14): a budget of exactly the encoded
//! state length admits the last step and one byte less refuses it, for two-sided edges, one-sided
//! chains with ghosts, a closed one-sided loop and boxes resting on them.

use physics::*;
use std::sync::Arc;

fn fx(value: i32) -> Fx {
    Fx::from_int(value)
}

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(fx(x), fx(y))
}

fn insert(id: u64, owner: u64, shape: ColliderShape) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(owner),
            local_pose: LocalPose::default(),
            shape,
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind: ColliderKind::Solid,
        },
    )
}

fn body(id: u64, kind: BodyKind, x: i32, y: i32) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind,
            pose: Pose {
                position: WorldPos::from_units(fx(x), fx(y)),
                rotation: Angle(0),
            },
            velocity: Velocity::default(),
        },
    )
}

fn chain(
    points: &[(i32, i32)],
    closed: bool,
    ghost: [Option<Vec2Fx>; 2],
    first: u32,
) -> ColliderShape {
    ColliderShape::Chain(ChainShape {
        points: Arc::from(points.iter().map(|&(x, y)| v(x, y)).collect::<Vec<_>>()),
        closed,
        ghost,
        sided: Sidedness::One,
        first_segment: first,
    })
}

/// Edges and chains of every layout with boxes resting on them, stepped until their `Segment`
/// contacts warm up; the last step adds one more ghosted chain (one-sided fronts face right of travel, so floors run right to left), so it holds the largest state.
fn run(budget: u32) -> Result<PhysicsWorld, PhysicsError> {
    let mut config = PhysicsConfig::default();
    config.limits.max_checkpoint_bytes = budget;
    let factory = Arc::new(FixedFactory::default());
    let mut world = PhysicsWorld::new(factory, fixed_backend_id(), config).unwrap();
    let dynamic = BodyKind::Dynamic {
        mass: Fx::ONE,
        inertia: Fx::ONE,
        ccd: false,
        can_sleep: false,
    };
    let half = Fx::ONE.div(fx(2));
    let unit_box = ColliderShape::Convex(ConvexShape::Box {
        half_extents: Vec2Fx::new(half, half),
    });
    let mut scene = vec![
        body(1, BodyKind::Static, 0, 0),
        insert(
            1,
            1,
            ColliderShape::Edge(EdgeShape {
                a: v(-8, 0),
                b: v(-2, 0),
                ghost: [None, None],
                sided: Sidedness::Two,
            }),
        ),
        insert(
            2,
            1,
            ColliderShape::Edge(EdgeShape {
                a: v(34, 0),
                b: v(30, 0),
                ghost: [Some(v(35, 1)), None],
                sided: Sidedness::One,
            }),
        ),
        insert(
            3,
            1,
            chain(
                &[(8, 0), (4, 0), (0, 0)],
                false,
                [Some(v(9, 1)), Some(v(-1, 1))],
                0,
            ),
        ),
        insert(
            4,
            1,
            chain(&[(12, 0), (20, 0), (20, 8), (12, 8)], true, [None, None], 5),
        ),
    ];
    for (id, x, y) in [(2, -5, 1), (3, 2, 1), (4, 6, 1), (5, 16, 9), (6, 32, 1)] {
        scene.push(body(id, dynamic, x, y));
        scene.push(insert(id + 10, id, unit_box.clone()));
    }
    world.step(&scene)?;
    for _ in 0..60 {
        world.step(&[])?;
    }
    world.step(&[insert(
        30,
        1,
        chain(&[(44, 0), (40, 0)], false, [None, Some(v(39, -1))], 2),
    )])?;
    Ok(world)
}

#[test]
fn checkpoint_budget_counts_segment_bytes_exactly() {
    let roomy = run(16 * 1024 * 1024).unwrap();
    assert!(
        roomy.warm_row_counts().1 >= 5,
        "{:?}",
        roomy.warm_row_counts()
    );
    let config = roomy.config().clone();
    let snapshot = roomy.snapshot();
    assert!(is_extended_checkpoint(&snapshot));
    let length = decode_checkpoint(&fixed_backend_id(), &config, &snapshot)
        .unwrap()
        .state
        .len() as u32;
    let state = |world: &PhysicsWorld| {
        let snapshot = world.snapshot();
        let decoded = decode_checkpoint(&fixed_backend_id(), world.config(), &snapshot).unwrap();
        decoded.state.to_vec()
    };
    assert_eq!(state(&run(length).unwrap()), state(&roomy));
    assert_eq!(
        run(length - 1).err(),
        Some(PhysicsError::LimitExceeded("checkpoint state bytes"))
    );
}
