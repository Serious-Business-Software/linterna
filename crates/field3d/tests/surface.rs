//! The triangles of a field: closed across blocks, facing outward, and the same on every platform.

use field3d::{CellSize3, Field3, FieldDef3, FieldEdit3, Shape3, Surface3};
use fixed::{Fx, Rng, StateHash, Vec3Fx, WorldPos3};
use std::collections::BTreeMap;

const SAMPLES: [i32; 3] = [64, 48, 48];

fn m(v: i32) -> Fx {
    Fx::from_int(v)
}

fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(m(x), m(y), m(z))
}

fn field(cell: CellSize3, base: Shape3) -> Field3 {
    Field3::new(FieldDef3 {
        cell,
        samples: SAMPLES.map(|n| n as u32),
        origin: WorldPos3::from_units(m(-8), m(-6), m(-6)),
        base,
        edited_chunks: 500,
    })
    .unwrap()
}

fn dug(seed: u32, cell: CellSize3) -> Field3 {
    let hill = Shape3::ball(m(5)).at(v(2, -3, 0)).made_of(2);
    let mut field = field(cell, Shape3::ground(Fx::ZERO).made_of(1).union(hill, m(1)));
    let mut r = Rng::new(seed);
    for i in 0..60 {
        let mut at = |most: i32| Fx(r.range(-most, most));
        let a = Vec3Fx::new(at(8 << 16), at(5 << 16), at(6 << 16));
        let b = a.add(Vec3Fx::new(at(1 << 16), at(1 << 16), at(1 << 16)));
        // Whole numbers often put the surface exactly on a sample.
        let shape = if i % 3 == 0 {
            Shape3::block(v(1, 1, 1), Fx::ZERO).at(v(i % 7 - 3, i % 5 - 2, i % 4))
        } else {
            Shape3::capsule(a, b, Fx(r.range(1 << 14, 3 << 15)))
        };
        let shape = shape.made_of(r.below(4) as u8);
        let edit = if r.chance(1, 3) {
            FieldEdit3::fill(shape)
        } else {
            FieldEdit3::carve(shape)
        };
        field.edit(&edit).unwrap();
    }
    field
}

fn surfaces(field: &Field3) -> Vec<(Vec3Fx, Surface3)> {
    let [nx, ny, nz] = field.blocks();
    let blocks = (0..nz).flat_map(|z| (0..ny).flat_map(move |y| (0..nx).map(move |x| [x, y, z])));
    blocks
        .map(|b| (field.block_corner(b), field.surface(b)))
        .collect()
}

/// The corners of every triangle in the world, in raw units.
fn triangles(field: &Field3) -> Vec<[[i64; 3]; 3]> {
    let mut all = Vec::new();
    for (corner, surface) in surfaces(field) {
        let place = |i: u32| {
            let p = corner.add(surface.points[i as usize]);
            [p.x, p.y, p.z].map(|c| i64::from(c.0))
        };
        all.extend(surface.triangles.iter().map(|t| t.map(place)));
    }
    all
}

fn cross(a: [i64; 3], b: [i64; 3], c: [i64; 3]) -> [i64; 3] {
    let (u, v) = (
        [0, 1, 2].map(|i| b[i] - a[i]),
        [0, 1, 2].map(|i| c[i] - a[i]),
    );
    [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ]
}

#[test]
fn every_edge_has_its_partner_except_where_the_field_ends() {
    for (seed, cell) in [
        (1, CellSize3::Quarter),
        (2, CellSize3::Quarter),
        (3, CellSize3::Eighth),
        (4, CellSize3::Half),
    ] {
        let field = dug(seed, cell);
        let triangles = triangles(&field);
        assert!(triangles.len() > 3_000, "{}", triangles.len());
        let mut edges = BTreeMap::new();
        for t in &triangles {
            assert_ne!(cross(t[0], t[1], t[2]), [0; 3], "no area: {t:?}");
            for i in 0..3 {
                // One way counts up and the other down, so that partners must also face the same way.
                let (a, b) = (t[i], t[(i + 1) % 3]);
                *edges.entry((a.min(b), a.max(b))).or_insert(0) += if a < b { 1 } else { -1 };
            }
        }
        let (size, corner) = (i64::from(cell.size().0), field.block_corner([0; 3]));
        let corner = [corner.x, corner.y, corner.z].map(|c| i64::from(c.0));
        let ends = |p: [i64; 3]| {
            (0..3).any(|i| {
                let at = p[i] - corner[i];
                at <= size || at >= (i64::from(SAMPLES[i]) - 2) * size
            })
        };
        for ((a, b), count) in edges {
            assert!(
                count == 0 || ends(a) && ends(b),
                "{cell:?} {a:?} {b:?}: {count}"
            );
        }
    }
}

#[test]
fn a_floating_ball_is_closed_round_and_faces_outward() {
    let field = field(
        CellSize3::Quarter,
        Shape3::ball(m(4)).at(v(-1, 0, 0)).made_of(7),
    );
    let mut volume = 0i128;
    for (corner, surface) in surfaces(&field) {
        for (point, normal) in surface.points.iter().zip(&surface.normals) {
            let out = corner.add(*point).sub(v(-1, 0, 0));
            assert!(
                (out.length().0 - m(4).0).abs() < 1_600,
                "a tenth of a cell off: {out:?}"
            );
            let straight = out.normalize_or_zero().sub(*normal).length();
            assert!(straight < Fx::ratio(1, 12), "{normal:?} at {out:?}");
        }
        assert!(surface.materials.iter().all(|m| *m == 7));
    }
    for [a, b, c] in triangles(&field) {
        let n = cross(a, b, c);
        volume += (0..3)
            .map(|i| i128::from(a[i]) * i128::from(n[i]))
            .sum::<i128>();
    }
    let cubic_metres = volume as f64 / 6.0 / 65_536f64.powi(3);
    let ball = 4.0 / 3.0 * std::f64::consts::PI * 64.0;
    assert!(
        (cubic_metres / ball - 1.0).abs() < 0.02,
        "{cubic_metres} of {ball}"
    );
}

#[test]
fn blocks_without_a_surface_are_empty() {
    let field = field(CellSize3::Quarter, Shape3::ground(Fx::ZERO));
    for (corner, surface) in surfaces(&field) {
        let crossed = corner.y.0 <= 0 && corner.y.0 + (4 << 16) > 0;
        assert_eq!(surface == Surface3::default(), !crossed, "{corner:?}");
    }
    assert_eq!(
        field.surface([4, 0, 0]),
        Surface3::default(),
        "past the last block"
    );
}

/// Every platform must give this. If the triangles change, so does everything that stands on them.
const PINNED: &str = "e7a8e65ba15fa2e1";

#[test]
fn the_triangles_are_the_pinned_ones() {
    let mut all = StateHash::default();
    for (block, (_, surface)) in (0..).zip(surfaces(&dug(9, CellSize3::Quarter))) {
        let raw = |p: &Vec3Fx| [p.x, p.y, p.z].map(|c| c.0 as u32);
        let mut words: Vec<u32> = surface
            .points
            .iter()
            .chain(&surface.normals)
            .flat_map(raw)
            .collect();
        words.extend(surface.materials.iter().map(|m| u32::from(*m)));
        words.extend(surface.triangles.iter().flatten());
        all = all.combine(StateHash::slot(block, &words));
    }
    assert_eq!(all.to_hex(), PINNED);
}
