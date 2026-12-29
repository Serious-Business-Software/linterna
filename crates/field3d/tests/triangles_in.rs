//! The triangles in a box are those of the surface that reach into it, with the same points.

use field3d::{CellSize3, Field3, FieldDef3, FieldEdit3, FieldTri3, Shape3};
use fixed::{Aabb3, Fx, Rng, Vec3Fx, WorldPos3};
use geom3d::triangle_normal;
use std::collections::BTreeMap;

fn m(v: i32) -> Fx {
    Fx::from_int(v)
}

fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(m(x), m(y), m(z))
}

fn raw(v: Vec3Fx) -> [i32; 3] {
    [v.x.0, v.y.0, v.z.0]
}

fn dug(seed: u32, cell: CellSize3) -> Field3 {
    let mut field = Field3::new(FieldDef3 {
        cell,
        samples: [64, 48, 48],
        origin: WorldPos3::from_units(m(-8), m(-6), m(-6)),
        base: Shape3::ground(Fx::ZERO).union(Shape3::ball(m(5)).at(v(2, -3, 0)), m(1)),
        edited_chunks: 500,
    })
    .unwrap();
    let mut r = Rng::new(seed);
    for i in 0..60 {
        let mut at = |most: i32| Fx(r.range(-most, most));
        let a = Vec3Fx::new(at(8 << 16), at(5 << 16), at(6 << 16));
        let b = a.add(Vec3Fx::new(at(1 << 16), at(1 << 16), at(1 << 16)));
        // Whole numbers put the surface exactly on samples, where points of cells fall together.
        let shape = if i % 3 == 0 {
            Shape3::block(v(1, 1, 1), Fx::ZERO).at(v(i % 7 - 3, i % 5 - 2, i % 4))
        } else {
            Shape3::capsule(a, b, Fx(r.range(1 << 14, 3 << 15)))
        };
        let edit = if r.chance(1, 3) {
            FieldEdit3::fill(shape)
        } else {
            FieldEdit3::carve(shape)
        };
        field.edit(&edit).unwrap();
    }
    field
}

/// Every triangle of the field, with the sides that it shares, worked out from the whole surface.
fn all(field: &Field3) -> Vec<FieldTri3> {
    let [nx, ny, nz] = field.blocks();
    let blocks = (0..nz).flat_map(|z| (0..ny).flat_map(move |y| (0..nx).map(move |x| [x, y, z])));
    let mut found: Vec<FieldTri3> = Vec::new();
    for block in blocks {
        let (corner, surface) = (field.block_corner(block), field.surface(block));
        for tri in &surface.triangles {
            let points = tri.map(|i| corner.add_sat(surface.points[i as usize]));
            let normal = triangle_normal(points).unwrap();
            found.push(FieldTri3 {
                points,
                normal,
                shared: [false; 3],
            });
        }
    }
    let side = |t: &FieldTri3, i: usize| {
        let (a, b) = (raw(t.points[i]), raw(t.points[(i + 1) % 3]));
        (a.min(b), a.max(b))
    };
    let mut sides: BTreeMap<_, Vec<usize>> = BTreeMap::new();
    for (n, tri) in found.iter().enumerate() {
        (0..3).for_each(|i| sides.entry(side(tri, i)).or_default().push(n));
    }
    let exact = |t: &FieldTri3| {
        let [a, b, c] = t.points.map(|p| raw(p).map(i128::from));
        let (u, w) = (
            [0, 1, 2].map(|i| b[i] - a[i]),
            [0, 1, 2].map(|i| c[i] - a[i]),
        );
        [1, 2, 0].map(|i| u[i] * w[(i + 1) % 3] - u[(i + 1) % 3] * w[i])
    };
    let shared: Vec<[bool; 3]> = (0..found.len())
        .map(|n| {
            [0, 1, 2].map(|i| {
                let others = &sides[&side(&found[n], i)];
                others.iter().any(|&o| {
                    let (a, b) = (exact(&found[n]), exact(&found[o]));
                    o != n && (0..3).map(|k| a[k] * b[k]).sum::<i128>() > 0
                })
            })
        })
        .collect();
    for (tri, shared) in found.iter_mut().zip(shared) {
        tri.shared = shared;
    }
    found
}

type Key = ([[i32; 3]; 3], [i32; 3], [bool; 3]);

fn sorted(mut tris: Vec<FieldTri3>) -> Vec<Key> {
    let key = |t: &FieldTri3| (t.points.map(raw), raw(t.normal), t.shared);
    tris.sort_by_key(key);
    tris.iter().map(key).collect()
}

fn check(field: &Field3, all: &[FieldTri3], bounds: Aabb3) -> usize {
    let mut got = Vec::new();
    field.triangles_in(bounds, &mut got);
    let reaches = |t: &&FieldTri3| Aabb3::from_points(&t.points).unwrap().overlaps(bounds);
    let want: Vec<_> = all.iter().filter(reaches).copied().collect();
    assert!(sorted(got.clone()) == sorted(want), "{bounds:?}");
    got.len()
}

#[test]
fn they_are_the_triangles_of_the_surface() {
    for (seed, cell) in [(1, CellSize3::Quarter), (2, CellSize3::Half)] {
        let field = dug(seed, cell);
        let all = all(&field);
        let mut r = Rng::new(seed);
        let mut found = 0;
        for i in 0..200 {
            let mut at = |most: i32| Fx(r.range(-most, most));
            let mut center = Vec3Fx::new(at(9 << 16), at(7 << 16), at(7 << 16));
            let mut half = Vec3Fx::new(at(1 << 16).abs(), at(1 << 16).abs(), at(1 << 16).abs());
            if i % 4 == 0 {
                // Sides exactly on samples.
                let snap = |v: Fx| Fx(v.0 >> 14 << 14);
                center = Vec3Fx::new(snap(center.x), snap(center.y), snap(center.z));
                half = Vec3Fx::new(snap(half.x), snap(half.y), snap(half.z));
            }
            let bounds = Aabb3::from_center_half_extents(center, half);
            found += check(&field, &all, bounds);
        }
        assert!(found > 700, "{found}");
    }
}

#[test]
fn a_box_around_all_has_every_triangle_once() {
    let field = dug(3, CellSize3::Quarter);
    let all = all(&field);
    let whole = Aabb3::from_center_half_extents(Vec3Fx::ZERO, Vec3Fx::splat(m(100)));
    assert_eq!(check(&field, &all, whole), all.len());
    let away = Aabb3::from_center_half_extents(v(100, 0, 0), Vec3Fx::ONE);
    assert_eq!(check(&field, &all, away), 0);
}

#[test]
fn flat_ground_shares_all_sides_but_those_at_its_end() {
    let field = Field3::new(FieldDef3 {
        cell: CellSize3::One,
        samples: [16, 16, 16],
        origin: WorldPos3::from_units(m(0), m(-8), m(0)),
        base: Shape3::ground(Fx::ratio(1, 3)),
        edited_chunks: 0,
    })
    .unwrap();
    let mut got = Vec::new();
    field.triangles_in(
        Aabb3::from_center_half_extents(v(8, 0, 8), Vec3Fx::splat(m(3))),
        &mut got,
    );
    assert!(got.len() >= 72, "{}", got.len());
    assert!(
        got.iter()
            .all(|t| t.normal == Vec3Fx::Y && t.shared == [true; 3])
    );
    got.clear();
    field.triangles_in(
        Aabb3::from_center_half_extents(v(0, 0, 8), Vec3Fx::ONE),
        &mut got,
    );
    assert!(got.iter().any(|t| t.shared != [true; 3]));
}
