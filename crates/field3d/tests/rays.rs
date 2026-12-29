//! A ray meets the nearest of the triangles that are drawn.

use field3d::{CellSize3, Field3, FieldDef3, FieldEdit3, Shape3};
use fixed::{Aabb3, Fx, Ray3, RayHit3, Rng, Vec3Fx, WorldPos3};
use geom3d::ray_triangle;

fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::from_int(x), Fx::from_int(y), Fx::from_int(z))
}

/// Ground with a ball of another material in it, 32 by 16 by 16 metres with its middle at the zero point.
fn ground(cell: CellSize3, samples: [u32; 3]) -> Field3 {
    Field3::new(FieldDef3 {
        cell,
        samples,
        origin: WorldPos3::from_units(Fx::from_int(-16), Fx::from_int(-8), Fx::from_int(-8)),
        base: Shape3::ground(Fx::ZERO).union(
            Shape3::ball(Fx::from_int(2)).at(v(4, 0, 0)).made_of(7),
            Fx::ZERO,
        ),
        edited_chunks: 500,
    })
    .unwrap()
}

fn dug(seed: u32) -> Field3 {
    let mut field = ground(CellSize3::Quarter, [128, 64, 64]);
    let mut r = Rng::new(seed);
    for i in 0..40 {
        let mut at = |most: i32| Fx(r.range(-(most << 16), most << 16));
        let a = Vec3Fx::new(at(15), at(6), at(7));
        let b = a.add(Vec3Fx::new(at(3), at(2), at(3)));
        let shape = if i % 4 == 0 {
            Shape3::block(v(1, 1, 1), Fx::ZERO).at(v(i % 9 - 4, i % 5 - 2, i % 7 - 3))
        } else {
            Shape3::capsule(a, b, Fx(r.range(1 << 15, 3 << 15)))
        };
        let edit = if r.chance(1, 4) {
            FieldEdit3::fill(shape)
        } else {
            FieldEdit3::carve(shape)
        };
        field.edit(&edit).unwrap();
    }
    field
}

#[test]
fn a_ray_meets_the_nearest_triangle() {
    let field = dug(5);
    let whole = Aabb3::from_center_half_extents(Vec3Fx::ZERO, v(100, 100, 100));
    let mut all = Vec::new();
    field.triangles_in(whole, &mut all);
    let mut r = Rng::new(9);
    let (mut hits, mut misses) = (0, 0);
    for i in 0..400 {
        let mut at = |most: i32| Fx(r.range(-(most << 16), most << 16));
        let mut from = Vec3Fx::new(at(20), at(10), at(10));
        let mut to = Vec3Fx::new(at(15), at(6), at(7));
        if i % 4 == 1 {
            // Along the sides of cells, where many games send their rays.
            let snap = |v: Fx| Fx(v.0 >> 14 << 14);
            from = Vec3Fx::new(snap(to.x), Fx::from_int(9), snap(to.z));
            to = Vec3Fx::new(from.x, to.y, from.z);
        }
        let way = to.sub(from);
        let Some(ray) = Ray3::new(from, way, way.length().add_sat(Fx::from_int(i % 9))) else {
            continue;
        };
        let nearest: Option<RayHit3> = all
            .iter()
            .filter_map(|t| ray_triangle(ray, t.points, t.normal))
            .min_by_key(|h| h.toi);
        let got = field.raycast(ray);
        assert_eq!(got.map(|h| h.toi), nearest.map(|h| h.toi), "{ray:?}");
        if let Some(hit) = got {
            assert!(field.distance(hit.point).abs() < Fx::ratio(1, 4));
            hits += 1;
        } else {
            misses += 1;
        }
    }
    assert!(hits > 150 && misses > 20, "{hits} {misses}");
}

#[test]
fn it_says_what_it_met() {
    let field = ground(CellSize3::Half, [64, 32, 32]);
    let down = |x: i32| Ray3::new(v(x, 6, 0), Vec3Fx::Y.neg(), Fx::from_int(20)).unwrap();
    let hit = field.raycast(down(-5)).unwrap();
    assert_eq!((hit.point, hit.normal), (v(-5, 0, 0), Vec3Fx::Y));
    assert_eq!(field.material_near(hit.point), Some(0));
    let hit = field.raycast(down(4)).unwrap();
    assert!(
        (hit.toi - Fx::from_int(4)).abs() < Fx::ratio(1, 8),
        "{hit:?}"
    );
    assert_eq!(field.material_near(hit.point), Some(7));
    assert_eq!(field.material_near(v(-5, 5, 0)), None);
    assert_eq!(field.material_near(v(500, 0, 0)), None);
}

#[test]
fn it_ends_where_it_should() {
    let field = ground(CellSize3::Half, [64, 32, 32]);
    let ray = |from, way, far| field.raycast(Ray3::new(from, way, Fx::from_int(far)).unwrap());
    let down = Vec3Fx::Y.neg();
    assert!(ray(v(-5, 6, 0), down, 5).is_none(), "too short");
    assert!(ray(v(-5, 6, 0), Vec3Fx::Y, 100).is_none(), "away");
    assert!(ray(v(100, 6, 0), down, 100).is_none(), "beside the field");
    assert!(ray(v(-5, 100, 0), down, 200).is_some(), "from far above");
    // From under the ground it meets the same surface from behind.
    let hit = ray(v(-5, -3, 0), Vec3Fx::Y, 100).unwrap();
    assert_eq!((hit.toi, hit.normal), (Fx::from_int(3), down));
    // The end of the box has no wall.
    assert!(ray(v(-20, -3, 0), Vec3Fx::X, 10).is_none());
}
