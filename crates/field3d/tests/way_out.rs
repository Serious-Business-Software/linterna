//! The way out of the ground leads to its surface, and what is in the air has none.

use field3d::{CellSize3, Field3, FieldDef3, FieldEdit3, Shape3};
use fixed::{Angle, Fx, QuatFx, Ray3, Rng, Vec3Fx, WorldPos3};

fn mm(v: i32) -> Fx {
    Fx::ratio(v, 1000)
}

fn at(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(mm(x), mm(y), mm(z))
}

/// 16 metres wide each way, with cells of a quarter of a metre.
fn field(base: Shape3) -> Field3 {
    let low = Fx::from_int(-8);
    Field3::new(FieldDef3 {
        cell: CellSize3::Quarter,
        samples: [64; 3],
        origin: WorldPos3::from_units(low, low, low),
        base,
        edited_chunks: 64,
    })
    .unwrap()
}

fn leads(got: Option<(Vec3Fx, Fx)>, way: Vec3Fx, far: i32) {
    let (out, depth) = got.unwrap();
    assert!(
        out.sub(way).length() < mm(5) && (depth - mm(far)).abs() < mm(3),
        "{out:?} {depth:?}"
    );
}

#[test]
fn it_is_the_shortest_way() {
    let flat = field(Shape3::ground(Fx::ZERO));
    for depth in [10, 200, 1100, 5000] {
        leads(flat.way_out(at(70, -depth, 110)), Vec3Fx::Y, depth);
    }
    assert_eq!(flat.way_out(at(70, 10, 110)), None);
    // A wall that is a metre thick, from the side that is nearer.
    let wall = field(Shape3::block(at(500, 6000, 6000), Fx::ZERO));
    leads(wall.way_out(at(200, 0, 0)), Vec3Fx::X, 300);
    leads(wall.way_out(at(-100, 0, 0)), Vec3Fx::X.neg(), 400);
}

#[test]
fn up_counts_for_more_than_down() {
    let slab = field(Shape3::block(at(7000, 1000, 7000), Fx::ZERO));
    leads(slab.way_out(at(50, 0, 0)), Vec3Fx::Y, 1000);
    leads(slab.way_out(at(50, -200, 0)), Vec3Fx::Y, 1200);
    leads(slab.way_out(at(50, -400, 0)), Vec3Fx::Y.neg(), 600);
}

#[test]
fn far_from_every_surface_it_is_up() {
    let deep = field(Shape3::block(Vec3Fx::splat(Fx::from_int(40)), Fx::ZERO));
    assert_eq!(
        deep.way_out(Vec3Fx::ZERO),
        Some((Vec3Fx::Y, Fx::from_int(8)))
    );
    // The sides of the field are open: past them is no ground.
    assert_eq!(deep.way_out(at(9000, 0, 0)), None);
}

#[test]
fn the_triangles_decide_what_is_inside() {
    let turn = QuatFx::from_axis_angle(Vec3Fx::Z, Angle::from_bits(1 << 29));
    let ridge = Shape3::block(at(2000, 2000, 6000), Fx::ZERO).turned(turn);
    let mut field = field(ridge.at(at(40, -2828, 0)));
    let mut r = Rng::new(3);
    for _ in 0..12 {
        let place = at(
            r.range(-3000, 3000),
            r.range(-3000, 0),
            r.range(-3000, 3000),
        );
        let hole = Shape3::ball(mm(r.range(300, 900))).at(place);
        field.edit(&FieldEdit3::carve(hole)).unwrap();
    }
    let mut all = Vec::new();
    field.faces_in(field.bounds(), &mut all);
    let (mut inside, mut tested) = (0, 0);
    for _ in 0..600 {
        let p = at(
            r.range(-2500, 2500),
            r.range(-2500, 200),
            r.range(-2500, 2500),
        );
        // If the first triangle above it is seen from behind, it is in the ground.
        let way = Vec3Fx::new(mm(130), Fx::ONE, mm(70));
        let ray = Ray3::new(p, way, Fx::from_int(20)).unwrap();
        let hits = all.iter().filter_map(|tri| {
            let hit = geom3d::ray_triangle(ray, tri.points, tri.normal)?;
            Some((hit.toi, tri.normal.dot(way)))
        });
        let hit = hits.min_by_key(|(far, _)| *far);
        let solid = hit.is_some_and(|(_, up)| up > Fx::ZERO);
        let out = field.way_out(p);
        // Closer to the surface than a millimetre either answer is right.
        if out.is_some_and(|(_, far)| far <= mm(1)) || hit.is_some_and(|hit| hit.0 <= mm(1)) {
            continue;
        }
        tested += 1;
        inside += usize::from(solid);
        assert_eq!(out.is_some(), solid, "{p:?} {hit:?} {out:?}");
        if let Some((way, far)) = out {
            // A little farther it is in the air.
            let after = field.way_out(p.add(way.scale_sat(far + mm(4))));
            assert!(after.is_none(), "{p:?} {out:?} {after:?}");
        }
    }
    assert!(tested > 550 && inside > 120, "{tested} {inside}");
}
