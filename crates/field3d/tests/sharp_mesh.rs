//! Meshes of shapes that keep their edges and corners.

use field3d::{CellSize3, Edges3, Shape3, ShapeMesh3};
use fixed::{Angle, Fx, QuatFx, Rng, StateHash, Vec3Fx};
use std::collections::BTreeMap;

fn m(v: i32) -> Fx {
    Fx::from_int(v)
}

fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(m(x), m(y), m(z))
}

fn point(r: &mut Rng, most: i32) -> Vec3Fx {
    let [x, y, z] = [0; 3].map(|_| Fx(r.range(-most, most)));
    Vec3Fx::new(x, y, z)
}

const CELL: i32 = 1 << 14;

fn sharp(shape: &Shape3) -> ShapeMesh3 {
    shape.to_mesh(CellSize3::Quarter, Edges3::Sharp).unwrap()
}

/// How far the farthest of `points` is from the mesh's nearest point.
fn missed(mesh: &ShapeMesh3, points: impl IntoIterator<Item = Vec3Fx>) -> Fx {
    let nearest = |to: Vec3Fx| mesh.points.iter().map(|p| p.sub(to).length()).min();
    points.into_iter().filter_map(nearest).max().unwrap()
}

fn closes(mesh: &ShapeMesh3) -> bool {
    let mut edges = BTreeMap::new();
    for t in &mesh.triangles {
        let [a, b, c] = t.map(|i| {
            let p = mesh.points[i as usize];
            [p.x.0, p.y.0, p.z.0]
        });
        for (from, to) in [(a, b), (b, c), (c, a)] {
            *edges.entry((from.min(to), from.max(to))).or_insert(0) +=
                if from < to { 1 } else { -1 };
        }
    }
    edges.values().all(|n| *n == 0)
}

fn corners(half: Vec3Fx) -> [Vec3Fx; 8] {
    [0, 1, 2, 3, 4, 5, 6, 7].map(|i| {
        let side = |bit: i32, v: Fx| if i >> bit & 1 == 0 { v } else { v.neg() };
        Vec3Fx::new(side(0, half.x), side(1, half.y), side(2, half.z))
    })
}

#[test]
fn a_cube_keeps_its_corners_wherever_it_lies() {
    let half = Vec3Fx::new(m(1), Fx::ratio(7, 5), Fx::ratio(4, 5));
    let mut r = Rng::new(47);
    for round in 0..40 {
        let mut turn = QuatFx::IDENTITY;
        let mut at = Vec3Fx::ZERO;
        if round > 0 {
            at = point(&mut r, 1 << 16);
        }
        if round > 10 {
            turn = QuatFx::from_axis_angle(point(&mut r, 1 << 16), Angle(r.next_u32()));
        }
        let cube = Shape3::block(half, Fx::ZERO).turned(turn).at(at);
        let mesh = sharp(&cube);
        let off = missed(&mesh, corners(half).map(|c| turn.rotate(c).add(at)));
        assert!(off.0 <= CELL / 64, "round {round}: {} of {CELL}", off.0);
        assert!(closes(&mesh));
        // Its sides are flat, with one normal, up to the edges. Next to an edge there can be a sliver that is not.
        let (mut all, mut wrong) = (0.0, 0.0);
        for (triangle, normals) in mesh.triangles.iter().zip(&mesh.normals) {
            let area = area(triangle.map(|i| mesh.points[i as usize]));
            let flat = normals.iter().all(|n| {
                let n = turn.conjugate().rotate(*n);
                n.x.abs().max(n.y.abs()).max(n.z.abs()) > Fx::ratio(999, 1000)
            });
            all += area;
            wrong += if flat { 0.0 } else { area };
        }
        assert!(wrong < all / 50.0, "round {round}: {wrong} of {all}");
        let whole = 8.0 * (1.4 + 0.8 + 1.4 * 0.8);
        assert!(
            (all - whole).abs() < whole / 100.0,
            "round {round}: {all} is not {whole}"
        );
    }
}

fn area(corners: [Vec3Fx; 3]) -> f64 {
    let [a, b, c] = corners.map(|p| [p.x, p.y, p.z].map(|c| f64::from(c.0) / 65536.0));
    let to = |p: [f64; 3]| [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
    let (u, w) = (to(b), to(c));
    let cross = [
        u[1] * w[2] - u[2] * w[1],
        u[2] * w[0] - u[0] * w[2],
        u[0] * w[1] - u[1] * w[0],
    ];
    cross.iter().map(|v| v * v).sum::<f64>().sqrt() / 2.0
}

#[test]
fn inner_corners_and_rims_are_kept_too() {
    // A notch cut out of a block, and a hole drilled through it.
    let block = Shape3::block(v(2, 2, 2), Fx::ZERO);
    let notch = block
        .clone()
        .subtract(Shape3::block(v(1, 1, 1), Fx::ZERO).at(v(2, 2, 2)), Fx::ZERO);
    let turn = QuatFx::from_axis_angle(v(1, 2, 3), Angle::from_degrees(33));
    let mesh = sharp(&notch.turned(turn));
    let inner = [v(1, 1, 1), v(1, 1, 2), v(1, 2, 1), v(2, 1, 1), v(2, 2, 1)];
    let off = missed(&mesh, inner.map(|p| turn.rotate(p)));
    assert!(off.0 <= CELL / 64, "{} of {CELL}", off.0);
    let mesh = sharp(&block.subtract(Shape3::cylinder(m(1), m(3)), Fx::ZERO));
    let rim = (0..90).map(|i| {
        let (sin, cos) = Angle::from_degrees(4 * i).sin_cos();
        Vec3Fx::new(cos, m(2), sin)
    });
    let from_axis = |p: &Vec3Fx| Vec3Fx::new(p.x, Fx::ZERO, p.z).length().0 - 65536;
    let on_rim =
        |p: &&Vec3Fx| from_axis(p).abs() < CELL / 32 && (p.y.0 - (2 << 16)).abs() < CELL / 64;
    let count = mesh.points.iter().filter(on_rim).count();
    assert!(count > 25, "a circle of 25 cells has {count} points on it");
    let in_the_hole = mesh
        .points
        .iter()
        .filter(|p| from_axis(p) < -CELL / 16)
        .count();
    assert_eq!(in_the_hole, 0);
    assert!(missed(&mesh, rim).0 < CELL);
    assert!(closes(&mesh));
}

#[test]
fn curved_sides_are_smooth_and_their_rims_are_not() {
    let drum = Shape3::cylinder(m(2), m(1));
    let mesh = sharp(&drum);
    let (mut ends, mut sides) = (0, 0);
    for (triangle, normals) in mesh.triangles.iter().zip(&mesh.normals) {
        for (i, n) in triangle.iter().zip(normals) {
            let p = mesh.points[*i as usize];
            let out = Vec3Fx::new(p.x, Fx::ZERO, p.z).normalize_or_zero();
            if n.y.abs() > Fx::ratio(1, 2) {
                assert!(
                    n.y.abs() > Fx::ratio(99, 100),
                    "an end faces up or down: {n:?}"
                );
                ends += 1;
            } else {
                assert!(
                    out.dot(*n) > Fx::ratio(98, 100),
                    "a side faces out: {n:?} at {p:?}"
                );
                sides += 1;
            }
        }
    }
    assert!(ends > 300 && sides > 300, "{ends} and {sides}");
}

#[test]
fn sharp_meshes_of_joined_shapes_close_on_the_shape() {
    let mut r = Rng::new(53);
    for _ in 0..40 {
        let (a, b) = (point(&mut r, 2 << 16), point(&mut r, 1 << 16));
        let size = |v: Fx| Fx(v.0.abs().max(1 << 15));
        let turn = QuatFx::from_axis_angle(b, Angle(r.next_u32()));
        let bar =
            Shape3::block(Vec3Fx::new(size(a.x), size(a.y), size(a.z)), Fx::ZERO).turned(turn);
        let drum = Shape3::cylinder(size(b.x), size(a.y)).at(b);
        let shape = match r.below(3) {
            0 => bar.union(drum, Fx::ZERO),
            1 => bar.subtract(drum, Fx::ZERO),
            _ => bar.intersect(drum, Fx::ZERO),
        };
        let mesh = sharp(&shape);
        assert!(closes(&mesh), "{shape:?}");
        for p in &mesh.points {
            assert!(shape.distance(*p).0.abs() <= CELL, "{shape:?} at {p:?}");
        }
    }
}

/// A simulation may stand on these triangles, so they are part of the format.
#[test]
fn a_gear_is_pinned() {
    let mut gear = Shape3::cylinder(m(2), Fx::ratio(1, 3));
    for i in 0..12 {
        let tooth = Shape3::block(
            Vec3Fx::new(Fx::ratio(1, 2), Fx::ratio(1, 3), Fx::ratio(1, 5)),
            Fx::ZERO,
        );
        let turn = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(30 * i));
        gear = gear.union(tooth.at(v(2, 0, 0)).turned(turn), Fx::ZERO);
    }
    let gear = gear.subtract(Shape3::cylinder(Fx::ratio(1, 2), m(1)), Fx::ZERO);
    let mesh = gear.to_mesh(CellSize3::Eighth, Edges3::Sharp).unwrap();
    let words = |v: &Vec3Fx| [v.x, v.y, v.z].map(|c| c.0.cast_unsigned());
    let mut all: Vec<u32> = mesh.points.iter().flat_map(words).collect();
    all.extend(mesh.triangles.iter().flatten());
    all.extend(mesh.normals.iter().flatten().flat_map(words));
    assert_eq!(StateHash::slot(0, &all).to_hex(), "e80287cd18f4b33c");
}
