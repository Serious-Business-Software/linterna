//! The fixed backend counts its checkpoint state bytes without encoding (shapes and maps contract,
//! fixed rule 14). For varied legacy and extended worlds, a budget of exactly the encoded state
//! length admits the step and one byte less refuses it, so the count and the encoder cannot drift.

use physics::keyed::{STREAM_BODY, chunk_tiles};
use physics::*;
use std::sync::Arc;
use world::ChunkCoord;

fn fx(value: i32) -> Fx {
    Fx::from_int(value)
}

fn half() -> Fx {
    Fx::ONE.div(fx(2))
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

fn dynamic() -> BodyKind {
    BodyKind::Dynamic {
        mass: Fx::ONE,
        inertia: Fx::ONE,
        ccd: false,
        can_sleep: true,
    }
}

fn collider(id: u64, owner: BodyId, shape: ColliderShape, kind: ColliderKind) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: owner,
            local_pose: LocalPose::default(),
            shape,
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind,
        },
    )
}

fn convex(shape: ConvexShape) -> ColliderShape {
    ColliderShape::Convex(shape)
}

/// Solid cells `from..to` on row `y`.
fn row(from: i32, to: i32, y: i32) -> ColliderShape {
    ColliderShape::TileMap {
        bounds: TileRect {
            min: TileCoord { x: from, y },
            size: [(to - from) as u32, 1],
        },
        solid: (from..to).map(|x| TileCoord { x, y }).collect(),
    }
}

fn joint(id: u64, a: u64, b: u64, kind: JointKind) -> PhysicsCommand {
    PhysicsCommand::InsertJoint(
        JointId(id),
        JointDef {
            bodies: [BodyId(a), BodyId(b)],
            anchors: [Vec2Fx::ZERO, Vec2Fx::ZERO],
            collide_connected: false,
            kind,
        },
    )
}

/// A scene with every body, shape, collider and joint kind the fixed backend accepts, stepped
/// until contacts warm up; `extended` adds keyed tiles and a parked body. The last step inserts
/// a large tile map, so it holds the largest state of the run.
fn run(budget: u32, extended: bool) -> Result<PhysicsWorld, PhysicsError> {
    let mut config = PhysicsConfig::default();
    config.limits.max_checkpoint_bytes = budget;
    let factory = Arc::new(FixedFactory::default());
    let mut world = PhysicsWorld::new(factory, fixed_backend_id(), config).unwrap();
    let solid = ColliderKind::Solid;
    let mut scene = vec![
        body(1, BodyKind::Static, 0, 0),
        collider(1, BodyId(1), row(-20, 20, -1), solid),
        body(2, dynamic(), 0, 1),
        collider(
            2,
            BodyId(2),
            convex(ConvexShape::Box {
                half_extents: Vec2Fx::new(half(), half()),
            }),
            solid,
        ),
        body(3, dynamic(), 3, 1),
        collider(
            3,
            BodyId(3),
            convex(ConvexShape::Circle { radius: half() }),
            solid,
        ),
        body(4, dynamic(), 6, 1),
        collider(
            4,
            BodyId(4),
            convex(ConvexShape::Capsule {
                half_segment: half(),
                radius: half(),
            }),
            solid,
        ),
        body(5, dynamic(), 9, 1),
        collider(
            5,
            BodyId(5),
            convex(ConvexShape::Aabb {
                half_extents: Vec2Fx::new(half(), half()),
            }),
            solid,
        ),
        body(6, dynamic(), -3, 1),
        collider(
            6,
            BodyId(6),
            convex(ConvexShape::Polygon {
                vertices: vec![
                    Vec2Fx::new(fx(-1), Fx::ZERO),
                    Vec2Fx::new(fx(1), Fx::ZERO),
                    Vec2Fx::new(Fx::ZERO, fx(1)),
                ],
            }),
            solid,
        ),
        body(7, BodyKind::Kinematic, -8, 6),
        collider(
            7,
            BodyId(7),
            convex(ConvexShape::Circle { radius: Fx::ONE }),
            ColliderKind::Sensor,
        ),
        collider(
            8,
            BodyId(1),
            convex(ConvexShape::Box {
                half_extents: Vec2Fx::new(fx(2), half()),
            }),
            ColliderKind::OneWay {
                local_normal: Vec2Fx::new(Fx::ZERO, Fx::ONE),
            },
        ),
        joint(1, 2, 3, JointKind::Distance { length: fx(3) }),
        joint(2, 3, 4, JointKind::Revolute),
        joint(
            3,
            4,
            5,
            JointKind::Prismatic {
                local_axis_a: Vec2Fx::new(Fx::ONE, Fx::ZERO),
                reference_angle: Angle(0),
                travel: Some([fx(-1), fx(1)]),
            },
        ),
        joint(
            4,
            5,
            6,
            JointKind::Prismatic {
                local_axis_a: Vec2Fx::new(Fx::ONE, Fx::ZERO),
                reference_angle: Angle(0),
                travel: None,
            },
        ),
        joint(
            5,
            6,
            2,
            JointKind::Weld {
                reference_angle: Angle(0),
            },
        ),
    ];
    if extended {
        scene.push(body(STREAM_BODY.0, BodyKind::Static, 0, 0));
        let chunk = chunk_tiles(0, ChunkCoord { x: 2, y: -1 }).unwrap();
        scene.push(PhysicsCommand::InsertCollider(
            chunk,
            match collider(9, STREAM_BODY, row(32, 48, -1), solid) {
                PhysicsCommand::InsertCollider(_, def) => def,
                _ => unreachable!(),
            },
        ));
        scene.push(body(9, dynamic(), 40, 1));
        scene.push(collider(
            9,
            BodyId(9),
            convex(ConvexShape::Box {
                half_extents: Vec2Fx::new(half(), half()),
            }),
            solid,
        ));
        scene.push(body(10, dynamic(), 60, 9));
        scene.push(collider(
            10,
            BodyId(10),
            convex(ConvexShape::Circle { radius: half() }),
            solid,
        ));
    }
    world.step(&scene)?;
    if extended {
        world.step(&[PhysicsCommand::Park(BodyId(10))])?;
    }
    for _ in 0..30 {
        world.step(&[])?;
    }
    world.step(&[collider(20, BodyId(1), row(-200, 200, -40), solid)])?;
    Ok(world)
}

#[test]
fn checkpoint_budget_counts_exact_state_bytes() {
    for extended in [false, true] {
        let roomy = run(16 * 1024 * 1024, extended).unwrap();
        let config = roomy.config().clone();
        let snapshot = roomy.snapshot();
        let length = decode_checkpoint(&fixed_backend_id(), &config, &snapshot)
            .unwrap()
            .state
            .len() as u32;
        assert_eq!(is_extended_checkpoint(&snapshot), extended);
        let exact = run(length, extended).unwrap();
        assert_eq!(exact.body(BodyId(2)), roomy.body(BodyId(2)));
        let refused = run(length - 1, extended).err();
        assert_eq!(
            refused,
            Some(PhysicsError::LimitExceeded("checkpoint state bytes")),
            "extended {extended}"
        );
    }
}
