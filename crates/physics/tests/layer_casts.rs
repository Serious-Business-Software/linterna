//! Test 24 (shapes and maps contract, rule 4 and SA-9): from starts outside every matching shape,
//! the same shapes as a layer and as chains built with `shape_colliders` give identical rays and
//! shape casts (times, hit points, normals, shapes, rings and segments), including at stitched
//! seams, vertex-0 splits, corners, holes and subdivision joints. Inside starts give time zero in
//! the layer and pass through in physics, and `line_of_sight_with_shapes` agrees with tiles plus
//! shapes.

use physics::keyed::{KeyedCollider, STREAM_BODY, decode_collider};
use physics::shapes::{ShapeColliderSettings, ShapePolicy, shape_colliders};
use physics::*;
use world::shapes::*;
use world::{Chunk, ChunkCoord, Tile, TileCoord, TileMap};

fn units(v: i32) -> Fx {
    Fx::from_int(v)
}

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(units(x), units(y))
}

fn w(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(units(x), units(y))
}

/// `x / 4` and `y / 4` units, for starts off the integer grid.
fn quarter(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx(x << 14), Fx(y << 14))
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

fn ring(points: &[(i32, i32)]) -> Vec<WorldPos> {
    points.iter().map(|&(x, y)| w(x, y)).collect()
}

fn filled(class: u16, flags: ShapeFlags, outer: &[(i32, i32)], holes: &[&[(i32, i32)]]) -> Shape {
    let geometry = WorldGeometry::Filled {
        outer: ring(outer),
        holes: holes.iter().map(|hole| ring(hole)).collect(),
    };
    Shape::from_world(ShapeClass(class), flags, 0, geometry).unwrap()
}

fn square(class: u16, flags: ShapeFlags, x0: i32, y0: i32, x1: i32, y1: i32) -> Shape {
    filled(class, flags, &[(x0, y0), (x1, y0), (x1, y1), (x0, y1)], &[])
}

fn line(flags: ShapeFlags, points: &[(i32, i32)], ghost: [Option<(i32, i32)>; 2]) -> Shape {
    let geometry = WorldGeometry::Polyline {
        points: ring(points),
        closed: false,
        ghost: ghost.map(|g| g.map(|(x, y)| w(x, y))),
    };
    Shape::from_world(ShapeClass(9), flags, 0, geometry).unwrap()
}

/// Two stitched squares (the left one's boundary splits at vertex 0), a holed square, an L of
/// three stitched squares (a concave stitched corner), a two-sided polyline, a one-sided polyline
/// with ghosts, a subdivided polyline, and an opaque square.
fn layer() -> ShapeLayer {
    let solid = ShapeFlags::SOLID;
    let shapes = [
        square(1, solid, 0, 0, 10, 10),
        square(1, solid, 10, 0, 20, 10),
        filled(
            1,
            solid,
            &[(40, 0), (60, 0), (60, 20), (40, 20)],
            &[&[(45, 5), (45, 15), (55, 15), (55, 5)]],
        ),
        square(2, solid, 0, 30, 10, 40),
        square(2, solid, 10, 30, 20, 40),
        square(2, solid, 0, 40, 10, 50),
        line(solid, &[(70, 0), (70, 10)], [None, None]),
        line(
            solid.union(ShapeFlags::ONE_SIDED),
            &[(80, 10), (80, 0), (90, 0)],
            [Some((78, 12)), Some((92, 2))],
        ),
        line(solid, &[(0, 100), (300, 100)], [None, None]),
        square(3, solid.union(ShapeFlags::OPAQUE), 100, 30, 104, 34),
    ];
    let mut layer = ShapeLayer::new();
    for shape in shapes {
        layer.insert(shape).unwrap();
    }
    layer
}

fn physics_world(layer: &ShapeLayer) -> Box<dyn PhysicsBackend> {
    let factory = FixedFactory::default();
    let id = factory.id().clone();
    let mut registry = Registry::default();
    registry.register(id.clone(), &factory).unwrap();
    let mut world = registry.create(&id, &PhysicsConfig::default()).unwrap();
    let ground = BodyDef {
        kind: BodyKind::Static,
        pose: Pose::default(),
        velocity: Velocity::default(),
    };
    let mut setup = vec![PhysicsCommand::InsertBody(STREAM_BODY, ground)];
    for (id, _) in layer.iter() {
        let colliders = shape_colliders(0, layer, id, &Policy, w(0, 0)).unwrap();
        setup.extend(
            colliders
                .into_iter()
                .map(|(id, def)| PhysicsCommand::InsertCollider(id, def)),
        );
    }
    world.step(&setup).unwrap();
    world
}

const FILTER: QueryFilter = QueryFilter {
    collision: CollisionFilter::ALL,
    exclude_body: None,
    include_sensors: false,
    include_one_way: true,
};

/// What both sides report: time, hit point, shape, ring, segment and normal.
type Seen = Option<(Fx, WorldPos, u32, u16, u32, Option<Vec2Fx>)>;

fn point(start: WorldPos, delta: Vec2Fx, toi: Fx) -> WorldPos {
    start + Vec2Fx::new(delta.x.mul(toi), delta.y.mul(toi))
}

fn from_layer(hit: Option<ShapeHit>, start: WorldPos, delta: Vec2Fx) -> Seen {
    hit.map(|hit| {
        let at = point(start, delta, hit.toi);
        (hit.toi, at, hit.shape.0, hit.ring, hit.segment, hit.normal)
    })
}

fn from_physics(hit: Option<FeatureHit>, start: WorldPos, delta: Vec2Fx) -> Seen {
    hit.map(|found| {
        let Some(KeyedCollider::ShapePiece { shape, ring, .. }) =
            decode_collider(found.hit.collider)
        else {
            panic!("hit a collider that is not a shape piece: {found:?}");
        };
        let at = point(start, delta, found.hit.toi);
        let segment = found.segment.expect("a chain hit names its segment");
        (found.hit.toi, at, shape.0, ring, segment, found.hit.normal)
    })
}

#[test]
fn layer_casts_match_physics_casts_from_outside() {
    let layer = layer();
    let world = physics_world(&layer);
    let all = ShapeFilter::ALL;

    // (start, delta) pairs, every start outside every filled shape and touching no boundary.
    let cases = [
        // Square edges, the vertex-0 corner of the stitched pair, and the stitched seam's top.
        (quarter(-20, 20), v(10, 0)),
        (quarter(-20, -20), v(10, 10)),
        (quarter(20, -20), v(0, 10)),
        (quarter(40, 60), v(0, -20)),
        (quarter(42, 60), v(-1, -20)),
        (quarter(-20, 41), v(10, -1)),
        (quarter(90, -4), v(-10, 10)),
        // Inside the hole, across it, at its corners, and grazing the outer ring's corners.
        (w(50, 10), v(10, 0)),
        (w(50, 10), v(-10, -10)),
        (w(50, 10), v(7, 7)),
        (quarter(150, -8), v(20, 3)),
        (quarter(244, -4), v(-3, 1)),
        // The L's concave corner, from outside it.
        (quarter(100, 220), v(-10, -10)),
        (quarter(100, 180), v(-10, 0)),
        // The polylines: both sides of the two-sided one, the one-sided one's front, back and
        // corner, and the subdivided one at a joint.
        (w(75, 5), v(-10, 0)),
        (w(65, 5), v(10, 0)),
        (w(75, 5), v(10, 0)),
        (w(85, 5), v(-10, 0)),
        (w(85, 5), v(0, -10)),
        (quarter(300, 60), v(10, -10)),
        (w(100, 120), v(0, -30)),
        (w(200, 90), v(0, 30)),
        (quarter(-40, 410), v(250, -5)),
        // Long casts within the physics query limit, and a miss.
        (w(-200, 5), v(250, 0)),
        (w(500, 500), v(10, 0)),
    ];
    let probes = [
        ConvexShape::Circle {
            radius: Fx::ONE.div(units(2)),
        },
        ConvexShape::Box {
            half_extents: Vec2Fx::new(Fx::ONE.div(units(2)), Fx::ONE.div(units(4))),
        },
        ConvexShape::Capsule {
            half_segment: Fx::ONE.div(units(2)),
            radius: Fx::ONE.div(units(8)),
        },
    ];
    let rotations = [Angle(0), Angle(1 << 29), Angle(0x1234_5678)];
    let mut hits = 0;
    for &(start, delta) in &cases {
        let ray = from_layer(layer.raycast(start, delta, &all).unwrap(), start, delta);
        let physics_ray = world.raycast_feature(start, delta, FILTER).unwrap();
        assert_eq!(
            ray,
            from_physics(physics_ray, start, delta),
            "ray {start:?} {delta:?}"
        );
        hits += usize::from(ray.is_some());
        for probe in &probes {
            for &rotation in &rotations {
                let placed = place_shape(probe, Vec2Fx::ZERO, rotation, LocalPose::default());
                let pose = Pose {
                    position: start,
                    rotation,
                };
                let cast = layer.shape_cast(&placed, start, delta, &all).unwrap();
                let cast = from_layer(cast, start, delta);
                let physics_cast = world
                    .shape_cast_feature(probe, pose, delta, FILTER)
                    .unwrap();
                let expected = from_physics(physics_cast, start, delta);
                assert_eq!(
                    cast, expected,
                    "{probe:?} at {rotation:?}, {start:?} {delta:?}"
                );
                if let Some((toi, ..)) = cast {
                    assert!(toi > Fx::ZERO, "{probe:?} {start:?} starts touching");
                }
            }
        }
    }
    assert!(hits >= 18, "only {hits} rays hit");

    // Inside starts: the layer hits at time zero with no normal, physics passes through the
    // one-sided boundary from behind.
    for (start, delta, shape) in [
        (w(5, 5), v(10, 0), 1),
        (w(42, 10), v(-10, 0), 3),
        (w(5, 45), v(0, -20), 6),
    ] {
        let hit = layer.raycast(start, delta, &all).unwrap().unwrap();
        assert_eq!((hit.toi, hit.shape.0, hit.normal), (Fx::ZERO, shape, None));
        let probe = ConvexShape::Circle {
            radius: Fx::ONE.div(units(4)),
        };
        let placed = place_shape(&probe, Vec2Fx::ZERO, Angle(0), LocalPose::default());
        let cast = layer
            .shape_cast(&placed, start, delta, &all)
            .unwrap()
            .unwrap();
        assert_eq!(
            (cast.toi, cast.shape.0, cast.normal),
            (Fx::ZERO, shape, None)
        );
        assert_eq!(world.raycast_feature(start, delta, FILTER).unwrap(), None);
        let pose = Pose {
            position: start,
            rotation: Angle(0),
        };
        assert_eq!(
            world
                .shape_cast_feature(&probe, pose, delta, FILTER)
                .unwrap(),
            None
        );
    }

    // Line of sight: only `OPAQUE` shapes block, and with tiles it is tiles and shapes together.
    let mut map = TileMap::new(7, 1, |_: u32, _: ChunkCoord| Chunk::filled(Tile::EMPTY));
    let wall = Tile {
        id: 1,
        solid: true,
        opaque: true,
    };
    map.set(TileCoord { x: 100, y: 40 }, wall);
    let sights = [
        (w(90, 32), w(110, 32), true, false),
        (quarter(360, 162), quarter(440, 162), false, true),
        (w(90, 36), w(110, 36), true, true),
        (w(5, 5), w(15, 5), true, true),
        (w(102, 32), w(102, 20), true, false),
        (w(90, 35), w(110, 33), true, false),
        (w(90, 34), w(110, 34), true, false),
    ];
    for (start, end, tiles_clear, shapes_clear) in sights {
        assert_eq!(
            world::line_of_sight(&map, start, end),
            Ok(tiles_clear),
            "{start:?}"
        );
        assert_eq!(
            layer.line_of_sight(start, end),
            Ok(shapes_clear),
            "{start:?}"
        );
        assert_eq!(
            layer.line_of_sight(end, start),
            Ok(shapes_clear || start == end),
            "{end:?}"
        );
        assert_eq!(
            line_of_sight_with_shapes(&map, &layer, start, end),
            Ok(tiles_clear && shapes_clear),
            "{start:?} to {end:?}"
        );
    }
    assert_eq!(
        layer.line_of_sight(w(0, 0), w(1_025, 0)),
        Err(ShapeError::QueryLimit)
    );
    assert_eq!(
        line_of_sight_with_shapes(&map, &layer, w(0, 200), w(800, 900)),
        Err(world::QueryError::RayLimit)
    );
}
