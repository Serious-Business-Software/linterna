//! Keyed tile seams across streamed chunk borders (shapes and maps contract, fixed rule 7): a box
//! sliding over a floor split into one keyed tile collider per chunk, as the streaming adapter
//! builds it, moves exactly as over one keyed map holding the same cells, without tipping.

use physics::keyed::{STREAM_BODY, chunk_tiles};
use physics::*;
use std::sync::Arc;
use world::ChunkCoord;

const SLICK: Material = Material {
    friction: Fx(0),
    restitution: Fx(0),
};

/// Solid cells `from..to` on row -1.
fn cells(from: i32, to: i32) -> ColliderShape {
    ColliderShape::TileMap {
        bounds: TileRect {
            min: TileCoord { x: from, y: -1 },
            size: [(to - from) as u32, 1],
        },
        solid: (from..to).map(|x| TileCoord { x, y: -1 }).collect(),
    }
}

fn floor(id: ColliderId, shape: ColliderShape) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        id,
        ColliderDef {
            body: STREAM_BODY,
            local_pose: LocalPose::default(),
            shape,
            filter: CollisionFilter::ALL,
            material: SLICK,
            kind: ColliderKind::Solid,
        },
    )
}

/// A world with a unit box at x = -400 sliding right at `speed` over the given floor.
fn world(floor: Vec<PhysicsCommand>, speed: i32) -> PhysicsWorld {
    let factory = Arc::new(FixedFactory::default());
    let mut world =
        PhysicsWorld::new(factory, fixed_backend_id(), PhysicsConfig::default()).unwrap();
    let half = Fx::ONE.div(Fx::from_int(2));
    let mut commands = vec![PhysicsCommand::InsertBody(
        STREAM_BODY,
        BodyDef {
            kind: BodyKind::Static,
            pose: Pose::default(),
            velocity: Velocity::default(),
        },
    )];
    commands.extend(floor);
    commands.push(PhysicsCommand::InsertBody(
        BodyId(1),
        BodyDef {
            kind: BodyKind::Dynamic {
                mass: Fx::ONE,
                inertia: Fx::ONE,
                ccd: false,
                can_sleep: false,
            },
            pose: Pose {
                position: WorldPos::from_units(Fx::from_int(-400), half),
                rotation: Angle(0),
            },
            velocity: Velocity {
                linear: Vec2Fx::new(Fx::from_int(speed), Fx::ZERO),
                angular: Fx::ZERO,
            },
        },
    ));
    commands.push(PhysicsCommand::InsertCollider(
        ColliderId(1),
        ColliderDef {
            body: BodyId(1),
            local_pose: LocalPose::default(),
            shape: ColliderShape::Convex(ConvexShape::Box {
                half_extents: Vec2Fx::new(half, half),
            }),
            filter: CollisionFilter::ALL,
            material: SLICK,
            kind: ColliderKind::Solid,
        },
    ));
    world.step(&commands).unwrap();
    world
}

#[test]
fn box_slides_across_streamed_chunk_borders() {
    for speed in [30, 240] {
        let whole = floor(
            chunk_tiles(0, ChunkCoord { x: 0, y: -1 }).unwrap(),
            cells(-480, 480),
        );
        let chunks = (-30..30)
            .map(|x| {
                let id = chunk_tiles(0, ChunkCoord { x, y: -1 }).unwrap();
                floor(id, cells(x * 16, x * 16 + 16))
            })
            .collect();
        let mut one = world(vec![whole], speed);
        let mut split = world(chunks, speed);
        for tick in 1..=180 {
            one.step(&[]).unwrap();
            split.step(&[]).unwrap();
            let body = split.body(BodyId(1)).unwrap();
            assert_eq!(
                Some(body),
                one.body(BodyId(1)),
                "speed {speed}, tick {tick}"
            );
            assert_eq!(body.pose.rotation, Angle(0), "speed {speed}, tick {tick}");
        }
        let x = one
            .config()
            .relative_raw(one.body(BodyId(1)).unwrap().pose.position)
            .unwrap()[0];
        let crossed = (x - (-400 << 16)) / (16 << 16);
        assert!(crossed >= 5, "speed {speed}: crossed {crossed} chunks");
    }
}
