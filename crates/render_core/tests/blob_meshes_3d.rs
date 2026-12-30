//! The skin of a blob: it lies on the surface that the game shoots at, closes, and moves smoothly between two ticks.

use fixed::{Fx, Rng, Vec3Fx};
use game::d3::Blob3;
use render_core::blob3d::{BlobMesh3d, BlobShape3d};
use std::collections::HashMap;

fn mm(n: i32) -> Fx {
    Fx::ratio(n, 1000)
}

fn any(rng: &mut Rng, reach: i32) -> Vec3Fx {
    let mut one = || mm((rng.next_u32() % (2 * reach as u32)) as i32 - reach);
    Vec3Fx::new(one(), one(), one())
}

fn blob(rng: &mut Rng, parts: usize) -> Blob3 {
    let mut blob = Blob3::new(mm((rng.next_u32() % 700) as i32));
    for i in 0..parts {
        let (at, radius) = (any(rng, 1000), mm(300 + (rng.next_u32() % 400) as i32));
        let to = if i % 3 == 0 { any(rng, 1000) } else { at };
        blob.capsule(at, to, radius, i as u8).unwrap();
    }
    blob
}

/// The size of a cell when there are `cells` along the longest side.
fn cell(shape: &BlobShape3d, cells: u32) -> f32 {
    let half = shape.around().unwrap().half;
    2.0 * half[0].max(half[1]).max(half[2]) / cells as f32
}

fn off(blob: &Blob3, p: [f32; 3]) -> f32 {
    let [x, y, z] = p.map(|v| Fx((v * 65536.0) as i32));
    blob.distance(Vec3Fx::new(x, y, z)).0 as f32 / 65536.0
}

fn assert_closed(mesh: &BlobMesh3d) {
    let mut sides: HashMap<(u32, u32), i32> = HashMap::new();
    for [a, b, c] in &mesh.triangles {
        for (from, to) in [(a, b), (b, c), (c, a)] {
            *sides.entry((*from.min(to), *from.max(to))).or_default() +=
                if from < to { 1 } else { -1 };
        }
    }
    assert!(!sides.is_empty() && sides.values().all(|n| *n == 0));
}

#[test]
fn the_skin_lies_on_the_surface_that_a_game_asks_about() {
    let mut rng = Rng::new(4);
    for n in 0..40 {
        let blob = blob(&mut rng, 1 + n % 32);
        let shape = BlobShape3d::new(&blob);
        for cells in [32, 16, 8] {
            let (mesh, cell) = (shape.mesh(cells), cell(&shape, cells));
            assert_closed(&mesh);
            for (i, &p) in mesh.points.iter().enumerate() {
                assert!(off(&blob, p).abs() < 0.5 * cell, "{n}, {cells}: a point");
                let normal = mesh.normals[i];
                let out = [0, 1, 2].map(|k| p[k] + normal[k] * 0.01);
                assert!(
                    off(&blob, out) > off(&blob, p),
                    "{n}, {cells}: the normal points out"
                );
            }
            let middles = mesh.triangles.iter().map(|t| {
                let [a, b, c] = t.map(|i| mesh.points[i as usize]);
                [0, 1, 2].map(|k| (a[k] + b[k] + c[k]) / 3.0)
            });
            // With only 8 cells, a triangle can cut across a thin place.
            for p in middles.filter(|_| cells > 8) {
                assert!(off(&blob, p).abs() < 0.5 * cell, "{n}, {cells}: a triangle");
            }
        }
    }
}

#[test]
fn a_ball_is_round_and_faces_out() {
    let mut ball = Blob3::new(Fx::ZERO);
    ball.ball(Vec3Fx::ZERO, Fx::ONE, 7).unwrap();
    let mesh = BlobShape3d::new(&ball).mesh(24);
    assert!(mesh.materials.iter().all(|m| *m == 7));
    for p in &mesh.points {
        assert!((p.iter().map(|v| v * v).sum::<f32>().sqrt() - 1.0).abs() < 1e-3);
    }
    // Six times the volume, from the triangles and the way that they face.
    let volume: f32 = mesh
        .triangles
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| mesh.points[i as usize]);
            a[0] * (b[1] * c[2] - b[2] * c[1])
                + a[1] * (b[2] * c[0] - b[0] * c[2])
                + a[2] * (b[0] * c[1] - b[1] * c[0])
        })
        .sum();
    let ball = 8.0 * std::f32::consts::PI;
    assert!((volume / ball - 1.0).abs() < 0.02, "{volume}");
}

#[test]
fn nothing_to_see_makes_no_mesh() {
    let empty = Blob3::new(Fx::ONE);
    assert_eq!(BlobShape3d::new(&empty).mesh(32), BlobMesh3d::default());
    let mut dot = Blob3::new(Fx::ZERO);
    dot.ball(Vec3Fx::ONE, Fx::ZERO, 0).unwrap();
    assert!(BlobShape3d::new(&dot).mesh(32).triangles.is_empty());
}
