//! Test 19: the fixed backend's query engine. Rays and shape casts hit convex, tile-map, edge and
//! chain colliders with physics fixed rule 4 (closed segments, time quantized toward the start,
//! time-zero overlaps without a normal, ties by time, collider ID, tile and segment), report the
//! segment they struck, pass one-sided chains from behind and never see parked bodies.

use physics::*;
use std::sync::Arc;

fn units(v: i32) -> Fx {
    Fx::from_int(v)
}

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(units(x), units(y))
}

fn at(x: Fx, y: Fx) -> WorldPos {
    WorldPos::from_units(x, y)
}

fn half() -> Fx {
    Fx::ONE.div(units(2))
}

fn backend() -> Box<dyn PhysicsBackend> {
    let factory = FixedFactory::default();
    let id = factory.id().clone();
    let mut registry = Registry::default();
    registry.register(id.clone(), &factory).unwrap();
    registry.create(&id, &PhysicsConfig::default()).unwrap()
}

fn body(id: u64, kind: BodyKind, position: Vec2Fx) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind,
            pose: Pose {
                position: at(position.x, position.y),
                rotation: Angle(0),
            },
            velocity: Velocity::default(),
        },
    )
}

fn collider(id: u64, owner: u64, shape: ColliderShape) -> PhysicsCommand {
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

fn boxed(x: i32, y: i32) -> ConvexShape {
    ConvexShape::Box {
        half_extents: Vec2Fx::new(Fx::from_int(x), Fx::from_int(y)),
    }
}

fn probe() -> ConvexShape {
    ConvexShape::Box {
        half_extents: Vec2Fx::new(half(), half()),
    }
}

fn all() -> QueryFilter {
    QueryFilter {
        collision: CollisionFilter::ALL,
        exclude_body: None,
        include_sensors: false,
        include_one_way: false,
    }
}

fn ray(world: &dyn PhysicsBackend, from: Vec2Fx, delta: Vec2Fx) -> Option<FeatureHit> {
    let found = world
        .raycast_feature(at(from.x, from.y), delta, all())
        .unwrap();
    // The plain query agrees with the feature query.
    let plain = world.raycast(at(from.x, from.y), delta, all()).unwrap();
    assert_eq!(plain, found.map(|hit| hit.hit));
    found
}

fn cast(world: &dyn PhysicsBackend, from: Vec2Fx, delta: Vec2Fx) -> Option<FeatureHit> {
    let start = Pose {
        position: at(from.x, from.y),
        rotation: Angle(0),
    };
    let found = world
        .shape_cast_feature(&probe(), start, delta, all())
        .unwrap();
    let plain = world.shape_cast(&probe(), start, delta, all()).unwrap();
    assert_eq!(plain, found.map(|hit| hit.hit));
    found
}

fn hit(
    toi: i32,
    collider: u64,
    tile: Option<TileCoord>,
    normal: Option<(i32, i32)>,
    segment: Option<u32>,
) -> Option<FeatureHit> {
    Some(FeatureHit {
        hit: Hit {
            toi: Fx(toi),
            collider: ColliderId(collider),
            tile,
            normal: normal.map(|(x, y)| v(x, y)),
        },
        segment,
    })
}

#[test]
fn fixed_queries_hit_every_collider_kind() {
    let mut world = backend();
    let kinematic = BodyKind::Kinematic;
    world
        .step(&[
            body(100, BodyKind::Static, v(0, 0)),
            body(101, BodyKind::Static, v(0, 10)),
            body(102, BodyKind::Static, v(0, 10)),
            body(103, kinematic, v(40, 0)),
            // A 2 by 2 box spanning y 9..11, and a wider one with the same bottom on another body.
            collider(1, 101, ColliderShape::Convex(boxed(1, 1))),
            // One solid tile spanning x 5..6, y 0..1.
            collider(
                2,
                100,
                ColliderShape::TileMap {
                    bounds: TileRect {
                        min: TileCoord { x: 0, y: 0 },
                        size: [8, 2],
                    },
                    solid: vec![TileCoord { x: 5, y: 0 }],
                },
            ),
            // A two-sided edge along y = -5.
            collider(
                3,
                100,
                ColliderShape::Edge(EdgeShape {
                    a: v(-2, -5),
                    b: v(2, -5),
                    ghost: [None, None],
                    sided: Sidedness::Two,
                }),
            ),
            // A one-sided floor facing up along y = 0 from x 26 down to 20, segments 10, 11, 12.
            collider(
                4,
                100,
                ColliderShape::Chain(ChainShape {
                    points: Arc::from(vec![v(26, 0), v(24, 0), v(22, 0), v(20, 0)]),
                    closed: false,
                    ghost: [None, None],
                    sided: Sidedness::One,
                    first_segment: 10,
                }),
            ),
            collider(5, 102, ColliderShape::Convex(boxed(2, 1))),
            collider(6, 103, ColliderShape::Convex(boxed(1, 1))),
        ])
        .unwrap();
    let world = world.as_mut();

    // Rays. Up into the boxes' shared bottom at y = 9: 9/20 of the way, rounded toward the
    // start, and the lower collider ID wins the tie.
    assert_eq!(
        ray(world, v(0, 0), v(0, 20)),
        hit(29_491, 1, None, Some((0, -1)), None)
    );
    // The endpoint counts.
    assert_eq!(
        ray(world, v(0, 0), v(0, 9)),
        hit(65_536, 1, None, Some((0, -1)), None)
    );
    // Excluding body 101 leaves the wider box.
    let mut filter = all();
    filter.exclude_body = Some(BodyId(101));
    let excluded = world
        .raycast_feature(at(Fx::ZERO, Fx::ZERO), v(0, 20), filter)
        .unwrap();
    assert_eq!(excluded, hit(29_491, 5, None, Some((0, -1)), None));
    // A ray starting inside reports time zero with no normal, and a zero displacement is a
    // point overlap test.
    assert_eq!(ray(world, v(0, 10), v(3, 0)), hit(0, 1, None, None, None));
    assert_eq!(ray(world, v(0, 10), v(0, 0)), hit(0, 1, None, None, None));
    assert_eq!(ray(world, v(0, 5), v(0, 0)), None);
    // Down onto the two-sided edge: an edge is segment 0.
    assert_eq!(
        ray(world, v(0, 0), v(0, -10)),
        hit(32_768, 3, None, Some((0, 1)), Some(0))
    );
    // Up from below the edge also hits it: two-sided.
    assert_eq!(
        ray(world, v(0, -8), v(0, 6)),
        hit(32_768, 3, None, Some((0, -1)), Some(0))
    );
    // Along the edge's line into its end: the reverse of the motion.
    assert_eq!(
        ray(world, v(-4, -5), v(4, 0)),
        hit(32_768, 3, None, Some((-1, 0)), Some(0))
    );
    // Across into the tile's left face: 2/4 of the way, with its grid coordinate.
    assert_eq!(
        ray(world, Vec2Fx::new(units(3), half()), v(4, 0)),
        hit(
            32_768,
            2,
            Some(TileCoord { x: 5, y: 0 }),
            Some((-1, 0)),
            None
        )
    );
    // Down onto the chain's middle segment, and onto the seam at x = 24, where the lower segment
    // wins with the face normal.
    assert_eq!(
        ray(world, v(23, 2), v(0, -4)),
        hit(32_768, 4, None, Some((0, 1)), Some(11))
    );
    assert_eq!(
        ray(world, v(24, 2), v(0, -4)),
        hit(32_768, 4, None, Some((0, 1)), Some(10))
    );
    // One-sided passage: from behind, the chain is not there.
    assert_eq!(ray(world, v(23, -2), v(0, 4)), None);

    // Shape casts with a unit box. Up into the boxes: the top reaches y = 9 after 8.5 of 20.
    assert_eq!(
        cast(world, v(0, 0), v(0, 20)),
        hit(27_852, 1, None, Some((0, -1)), None)
    );
    // Starting inside both boxes: time zero, no normal, lower ID.
    assert_eq!(cast(world, v(0, 10), v(1, 0)), hit(0, 1, None, None, None));
    // Into the tile: the right face reaches x = 5 after 1.5 of 4.
    assert_eq!(
        cast(world, Vec2Fx::new(units(3), half()), v(4, 0)),
        hit(
            24_576,
            2,
            Some(TileCoord { x: 5, y: 0 }),
            Some((-1, 0)),
            None
        )
    );
    // Onto the edge from above: the bottom reaches y = -5 after 4.5 of 9.
    assert_eq!(
        cast(world, v(0, 0), v(0, -9)),
        hit(32_768, 3, None, Some((0, 1)), Some(0))
    );
    // Onto the chain inside one segment, and across the seam at x = 24.
    assert_eq!(
        cast(world, v(23, 2), v(0, -4)),
        hit(24_576, 4, None, Some((0, 1)), Some(11))
    );
    assert_eq!(
        cast(world, v(24, 2), v(0, -4)),
        hit(24_576, 4, None, Some((0, 1)), Some(10))
    );
    assert_eq!(cast(world, v(23, -2), v(0, 4)), None);

    // The kinematic box at (40, 0): seen, then invisible while parked, then seen again.
    let up = |world: &dyn PhysicsBackend| ray(world, v(40, -5), v(0, 10));
    let seen = hit(26_214, 6, None, Some((0, -1)), None);
    assert_eq!(up(world), seen);
    assert_eq!(
        cast(world, v(40, -5), v(0, 10)),
        hit(22_937, 6, None, Some((0, -1)), None)
    );
    world.step(&[PhysicsCommand::Park(BodyId(103))]).unwrap();
    assert!(world.is_parked(BodyId(103)));
    assert_eq!(up(world), None);
    assert_eq!(cast(world, v(40, -5), v(0, 10)), None);
    world.step(&[PhysicsCommand::Unpark(BodyId(103))]).unwrap();
    assert_eq!(up(world), seen);
}

#[test]
fn cached_misses_do_not_hide_new_endpoint_hits_or_survive_restore() {
    let mut w = backend();
    let add = |id, x| {
        [
            body(id, BodyKind::Static, v(x, 0)),
            collider(id, id, ColliderShape::Convex(boxed(1, 1))),
        ]
    };
    w.step(&add(1, 30)).unwrap();
    let saved = w.snapshot();
    assert_eq!(ray(&*w, v(0, 0), v(10, 0)), None);
    assert_eq!(saved, w.snapshot());
    w.step(&add(2, 11)).unwrap();
    assert_eq!(ray(&*w, v(0, 0), v(10, 0)).unwrap().hit.toi, Fx::ONE);
    assert!(cast(&*w, v(0, 0), v(10, 0)).is_some());
    w.restore(&saved).unwrap();
    assert_eq!(cast(&*w, v(0, 0), v(10, 0)), None);
    assert!(ray(&*w, v(40, 0), v(-10, 0)).is_some());
}
