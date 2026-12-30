//! A shape as a mesh: it closes, it faces outward, it lies on the shape, and what is refused.

use field3d::{CellSize3, Edges3, Shape3, ShapeError3, ShapeMesh3};
use fixed::{Angle, Fx, QuatFx, Rng, Vec3Fx};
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

fn round(shape: &Shape3) -> ShapeMesh3 {
    shape.to_mesh(CellSize3::Quarter, Edges3::Round).unwrap()
}

/// Every edge runs as often one way as the other. Points that fall together count as one.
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

/// Six times the volume of a closed mesh, in cubic metres. Above zero if it faces outward.
fn volume(mesh: &ShapeMesh3) -> f64 {
    let f = |i: u32| {
        let p = mesh.points[i as usize];
        [p.x, p.y, p.z].map(|c| f64::from(c.0) / 65536.0)
    };
    let six = mesh.triangles.iter().map(|t| {
        let [a, b, c] = t.map(f);
        a[0] * (b[1] * c[2] - b[2] * c[1])
            + a[1] * (b[2] * c[0] - b[0] * c[2])
            + a[2] * (b[0] * c[1] - b[1] * c[0])
    });
    six.sum::<f64>() / 6.0
}

fn random_shape(r: &mut Rng, depth: u32) -> Shape3 {
    let size = Fx(r.range(1 << 14, 2 << 16));
    if depth == 0 {
        let a = point(r, 2 << 16);
        return match r.below(5) {
            0 => Shape3::ball(size),
            1 => Shape3::block(Vec3Fx::new(size, a.x.abs(), a.y.abs()), Fx::ZERO),
            2 => Shape3::cylinder(size, a.x.abs()),
            3 => Shape3::cone(size, a.x.abs()),
            _ => Shape3::torus(size, Fx(size.0 / 3)),
        };
    }
    let (a, b) = (random_shape(r, depth - 1), random_shape(r, depth - 1));
    let blend = if r.below(2) == 0 {
        Fx::ZERO
    } else {
        Fx(size.0 / 2)
    };
    let joined = match r.below(4) {
        0 => a.subtract(b, blend),
        1 => a.intersect(b, blend),
        _ => a.union(b, blend),
    };
    let turn = QuatFx::from_axis_angle(point(r, 1 << 16), Angle(r.next_u32()));
    joined.turned(turn).at(point(r, 1 << 16))
}

#[test]
fn every_mesh_closes_and_faces_outward() {
    let (mut r, mut meshes) = (Rng::new(43), 0);
    for i in 0..60 {
        let shape = random_shape(&mut r, i % 3);
        let mesh = round(&shape);
        assert!(closes(&mesh), "{shape:?}");
        assert_eq!(mesh.points.len(), mesh.materials.len());
        assert_eq!(mesh.triangles.len(), mesh.normals.len());
        if !mesh.triangles.is_empty() {
            meshes += 1;
            assert!(volume(&mesh) > 0.0, "{shape:?}");
        }
    }
    assert!(meshes > 40, "only {meshes} shapes had a surface");
}

#[test]
fn a_ball_is_as_large_as_it_says() {
    let ball = Shape3::ball(m(3)).at(v(5, -2, 1));
    let mesh = round(&ball);
    for p in &mesh.points {
        assert!(ball.distance(*p).abs() < Fx::ratio(1, 80), "{p:?}");
    }
    let off = volume(&mesh) / (36.0 * std::f64::consts::PI);
    assert!((0.99..1.0).contains(&off), "{off}");
    for (triangle, normals) in mesh.triangles.iter().zip(&mesh.normals) {
        for (i, n) in triangle.iter().zip(normals) {
            assert!((n.length().0 - 65536).abs() < 8, "one long: {n:?}");
            let out = mesh.points[*i as usize]
                .sub(v(5, -2, 1))
                .normalize_or_zero();
            assert!(out.dot(*n) > Fx::ratio(99, 100), "{out:?} and {n:?}");
        }
    }
}

#[test]
fn each_point_is_made_of_what_the_shape_is_made_of() {
    let two = Shape3::ball(m(1)).made_of(4).at(v(-2, 0, 0));
    let two = two.union(Shape3::ball(m(1)).made_of(9).at(v(2, 0, 0)), Fx::ZERO);
    let mesh = round(&two);
    assert!(mesh.points.len() > 100);
    for (p, material) in mesh.points.iter().zip(&mesh.materials) {
        assert_eq!(*material, if p.x < Fx::ZERO { 4 } else { 9 });
    }
}

#[test]
fn what_cannot_be_a_mesh_is_refused() {
    let cell = CellSize3::One;
    let mesh = |s: &Shape3| s.to_mesh(cell, Edges3::Round);
    let endless = [Shape3::ground(m(2)), Shape3::hills(1, m(2), m(9))];
    for shape in endless {
        assert_eq!(mesh(&shape), Err(ShapeError3::Endless));
        let cut = shape.intersect(Shape3::block(v(4, 4, 4), Fx::ZERO), Fx::ZERO);
        assert!(closes(&mesh(&cut).unwrap()));
    }
    let far = Shape3::ball(m(1)).at(v(16_384, 0, 0));
    assert_eq!(mesh(&far), Err(ShapeError3::TooFar));
    let large = Shape3::block(v(3, 200, 3), Fx::ZERO);
    assert_eq!(mesh(&large), Err(ShapeError3::TooLarge([9, 403, 9])));
    let most = Shape3::block(v(126, 1, 1), Fx::ZERO);
    assert!(closes(&mesh(&most).unwrap()));
    let nothing = mesh(&Shape3::ball(Fx::ZERO)).unwrap();
    assert_eq!(nothing, ShapeMesh3::default());
}
