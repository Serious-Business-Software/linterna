//! Test 51 of the shapes and maps contract (fixed rule 9, SB-14): imported areas over
//! `MAX_SHAPE_EXTENT` are clipped into valid pieces whose total area matches the input within
//! the rounding bound, repair's dropped rings are counted, areas past the `Vec2Fx` span stay
//! `oversized`, and a box slides across every seam between the pieces of a clipped slab without
//! catching (rule 15 stitches the pieces' shared edges).

use std::sync::Arc;

use geom::ring_area2;
use physics::keyed::STREAM_BODY;
use physics::shapes::{ShapeColliderSettings, ShapePolicy, shape_colliders};
use physics::*;
use world::import::*;
use world::shapes::*;

fn units(v: i32) -> Fx {
    Fx::from_int(v)
}

fn half() -> Fx {
    Fx::ONE.div(units(2))
}

/// A planar point `x` meters east and `y` north, one unit per meter from the world origin.
fn m(x: i64, y: i64) -> GeoCoord {
    GeoCoord {
        lat_e7: y * 10_000_000,
        lon_e7: x * 10_000_000,
    }
}

fn area(id: i64, outer: &[(i64, i64)], holes: &[&[(i64, i64)]]) -> GeoFeature {
    let ring = |r: &[(i64, i64)]| r.iter().map(|&(x, y)| m(x, y)).collect::<Vec<_>>();
    GeoFeature {
        source: GeoSource::Way(id),
        part: 0,
        geometry: GeoGeometry::Area {
            outer: ring(outer),
            holes: holes.iter().map(|h| ring(h)).collect(),
        },
        properties: [("building".to_owned(), "yes".to_owned())].into(),
    }
}

fn import(features: &[GeoFeature]) -> GeoImport {
    let rules = GeoRules {
        rules: vec![GeoRule {
            when: [("building".to_owned(), "*".to_owned())].into(),
            kinds: Vec::new(),
            shape: Some((ShapeClass(1), ShapeFlags::SOLID, 0)),
            tile: None,
        }],
    };
    let projection = Projection::Planar {
        origin: m(0, 0),
        world_origin: WorldPos::default(),
        units_per_meter: Fx::ONE,
    };
    let built = build(features, &projection, &rules).unwrap();
    assert_eq!(build(features, &projection, &rules).unwrap(), built);
    built
}

fn layer(built: &GeoImport) -> ShapeLayer {
    ShapeLayer::with_base(Arc::new(built.shapes.clone()))
}

/// Doubled area in raw units squared, holes subtracted.
fn area2(shape: &Shape) -> i128 {
    match &shape.geometry {
        ShapeGeometry::Filled { outer, holes } => {
            ring_area2(outer) + holes.iter().map(|h| ring_area2(h)).sum::<i128>()
        }
        other => panic!("not filled: {other:?}"),
    }
}

/// Doubled area and perimeter of a ring in raw units, from whole-unit corners.
fn exact(ring: &[(i64, i64)]) -> (i128, i128) {
    let raw = |(x, y): (i64, i64)| (i128::from(x) << 16, i128::from(y) << 16);
    let n = ring.len();
    let (mut a2, mut perimeter) = (0, 0);
    for i in 0..n {
        let ((x0, y0), (x1, y1)) = (raw(ring[i]), raw(ring[(i + 1) % n]));
        a2 += x0 * y1 - x1 * y0;
        perimeter += (x1 - x0).abs().max((y1 - y0).abs()) * 2;
    }
    (a2.abs(), perimeter)
}

fn assert_pieces_fit(layer: &ShapeLayer) {
    for (id, shape) in layer.iter() {
        shape.validate().unwrap();
        let bounds = shape.bounds();
        let span = bounds.min().delta_to(bounds.max());
        assert!(
            span.x <= MAX_SHAPE_EXTENT && span.y <= MAX_SHAPE_EXTENT,
            "{id:?} spans {span:?}"
        );
    }
}

struct Policy;

impl ShapePolicy for Policy {
    fn collider(&self, _: ShapeClass, _: ShapeFlags) -> Option<ShapeColliderSettings> {
        Some(ShapeColliderSettings {
            filter: CollisionFilter::ALL,
            material: Material::default(),
        })
    }
}

fn backend() -> Box<dyn PhysicsBackend> {
    let factory = FixedFactory::default();
    let id = factory.id().clone();
    let mut registry = Registry::default();
    registry.register(id.clone(), &factory).unwrap();
    registry.create(&id, &PhysicsConfig::default()).unwrap()
}

fn unit_box(id: u64, x: i32) -> [PhysicsCommand; 2] {
    let body = BodyId(id);
    [
        PhysicsCommand::InsertBody(
            body,
            BodyDef {
                kind: BodyKind::Dynamic {
                    mass: Fx::ONE,
                    inertia: Fx::ONE,
                    ccd: false,
                    can_sleep: true,
                },
                pose: Pose {
                    position: WorldPos::from_units(units(x), half()),
                    rotation: Angle(0),
                },
                velocity: Velocity::default(),
            },
        ),
        PhysicsCommand::InsertCollider(
            ColliderId(id),
            ColliderDef {
                body,
                local_pose: LocalPose::default(),
                shape: ColliderShape::Convex(ConvexShape::Box {
                    half_extents: Vec2Fx::new(half(), half()),
                }),
                filter: CollisionFilter::ALL,
                material: Material {
                    friction: Fx::ZERO,
                    restitution: Fx::ZERO,
                },
                kind: ColliderKind::Solid,
            },
        ),
    ]
}

#[test]
fn oversized_areas_clip_and_stitch_on_import() {
    // A 10,000 by 4 slab becomes three pieces cut at 4096 and 8192, with nothing lost.
    let slab = [(0, -4), (10_000, -4), (10_000, 0), (0, 0)];
    let built = import(&[area(1, &slab, &[])]);
    assert!(built.report.skipped.is_empty(), "{:?}", built.report);
    let slabs = layer(&built);
    assert_eq!(slabs.iter().count(), 3);
    assert_pieces_fit(&slabs);
    let anchors: Vec<i32> = slabs.iter().map(|(_, s)| s.anchor.chunk[0]).collect();
    assert_eq!(anchors, [0, 4, 8]);
    let total: i128 = slabs.iter().map(|(_, s)| area2(s)).sum();
    assert_eq!(total, exact(&slab).0);

    // Slanted edges round where the cuts cross them; a hole straddles the first seam and
    // another sits inside one cell. The pieces' area matches within (vertices + 4) raw units
    // times the perimeter per piece.
    let outer = [(0, 0), (9000, 300), (8800, 9000), (200, 8500)];
    let straddling = [(4000, 4000), (3950, 4200), (4150, 4300), (4200, 4050)];
    let inside = [(1000, 1000), (1000, 1100), (1100, 1100)];
    let built = import(&[area(2, &outer, &[&straddling, &inside])]);
    assert!(built.report.skipped.is_empty(), "{:?}", built.report);
    let pieces = layer(&built);
    assert_pieces_fit(&pieces);
    assert_eq!(pieces.iter().count(), 9);
    let holed = pieces.iter().filter(|(_, s)| s.rings() > 1).count();
    assert_eq!(holed, 1, "only the inside hole stays a hole");
    let total: i128 = pieces.iter().map(|(_, s)| area2(s)).sum();
    let (outer2, perimeter) = exact(&outer);
    let expected = outer2 - exact(&straddling).0 - exact(&inside).0;
    let bound = 9 * (4 + 4 + 3 + 4) * perimeter;
    assert!(
        (total - expected).abs() <= bound,
        "area {total} against {expected}"
    );

    // Past the `Vec2Fx` span relative to its own minimum corner, an area is still oversized.
    let wide = import(&[area(3, &[(0, 0), (40_000, 0), (40_000, 10), (0, 10)], &[])]);
    assert_eq!(wide.report.skipped, [("oversized".to_owned(), 1)].into());
    assert_eq!(layer(&wide).iter().count(), 0);

    // A frictionless box slides across each seam of the slab at constant speed without a bump.
    let mut setup = vec![PhysicsCommand::InsertBody(
        STREAM_BODY,
        BodyDef {
            kind: BodyKind::Static,
            pose: Pose::default(),
            velocity: Velocity::default(),
        },
    )];
    let origin = WorldPos::default();
    for (id, _) in slabs.iter() {
        let colliders = shape_colliders(0, &slabs, id, &Policy, origin).unwrap();
        setup.extend(
            colliders
                .into_iter()
                .map(|(id, def)| PhysicsCommand::InsertCollider(id, def)),
        );
    }
    let seams = [4096, 8192];
    for (i, seam) in seams.iter().enumerate() {
        setup.extend(unit_box(1 + i as u64, seam - 2));
    }
    let mut world = backend();
    world.step(&setup).unwrap();
    for _ in 0..10 {
        world.step(&[]).unwrap();
    }
    let push = Velocity {
        linear: Vec2Fx::new(units(3), Fx::ZERO),
        angular: Fx::ZERO,
    };
    let pushes: Vec<_> = (0..seams.len())
        .map(|i| PhysicsCommand::SetVelocity(BodyId(1 + i as u64), push))
        .collect();
    world.step(&pushes).unwrap();
    for tick in 0..60 {
        world.step(&[]).unwrap();
        for i in 0..seams.len() {
            let body = world.body(BodyId(1 + i as u64)).unwrap();
            let velocity = body.velocity.linear;
            assert!(
                velocity.x.sub(units(3)).abs() < Fx::ONE.div(units(64))
                    && velocity.y.abs() < Fx::ONE.div(units(16)),
                "box {i}, tick {tick}: {velocity:?}"
            );
            let y = origin.delta_to(body.pose.position).y;
            assert!(
                y.sub(half()).abs() < Fx::ONE.div(units(32)),
                "box {i}, tick {tick}: {y:?}"
            );
        }
    }
    for (i, seam) in seams.iter().enumerate() {
        let x = origin
            .delta_to(world.body(BodyId(1 + i as u64)).unwrap().pose.position)
            .x;
        assert!(x > units(seam + 1), "box {i} never crossed {seam}: {x:?}");
    }
}
