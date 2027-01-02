//! A ray through the tree of a mesh finds what testing each triangle alone finds.

use fixed::{Fx, Ray3, Vec3Fx, rand, rand_below};
use geom3d::TriMesh3;

fn num(seed: u32, n: u32, reach: i32) -> Fx {
    Fx(rand_below(rand(seed, 2, n, 6), 2 * reach as u32) as i32 - reach)
}

fn vec(seed: u32, n: u32, reach: i32) -> Vec3Fx {
    Vec3Fx::new(
        num(seed, 3 * n, reach),
        num(seed, 3 * n + 1, reach),
        num(seed, 3 * n + 2, reach),
    )
}

/// Triangles all over a cube, those of some seeds flat on whole heights so that many boxes have no thickness.
fn triangles(seed: u32) -> Vec<[Vec3Fx; 3]> {
    let count = [1, 5, 40, 150][seed as usize % 4];
    let mut out = Vec::new();
    for t in 0..count {
        let at = vec(seed, 10 * t, 8 << 16);
        let mut tri = [1, 2, 3].map(|k| at.add_sat(vec(seed, 10 * t + k, 2 << 16)));
        if seed.is_multiple_of(3) {
            let height = Fx::from_int(t as i32 % 7 - 3);
            for p in &mut tri {
                p.y = height;
            }
        }
        if TriMesh3::build(tri.to_vec(), vec![[0, 1, 2]]).is_ok() {
            out.push(tri);
        }
    }
    out
}

#[test]
fn a_mesh_gives_the_nearest_of_its_triangles() {
    let (mut hits, mut misses, mut shared) = (0, 0, 0);
    for seed in 0..40 {
        let tris = triangles(seed);
        let alone: Vec<TriMesh3> = tris
            .iter()
            .map(|t| TriMesh3::build(t.to_vec(), vec![[0, 1, 2]]).unwrap())
            .collect();
        let faces = (0..tris.len() as u32)
            .map(|t| [3 * t, 3 * t + 1, 3 * t + 2])
            .collect();
        let mesh = TriMesh3::build(tris.concat(), faces).unwrap();
        for r in 0..150 {
            let n = 5000 + 4 * r;
            // Some start outside the mesh, some inside and some on a corner of a triangle.
            let from = match r % 3 {
                0 => vec(seed, n, 20 << 16),
                1 => vec(seed, n, 6 << 16),
                _ => tris[r as usize % tris.len()][0],
            };
            // Some run along an axis, some through the middle of a triangle.
            let aim = tris[(7 * r) as usize % tris.len()];
            let third = Fx::ratio(1, 3);
            let middle = aim
                .iter()
                .fold(Vec3Fx::ZERO, |sum, p| sum.add_sat(p.scale_sat(third)));
            let dir = match r % 5 {
                0 => [Vec3Fx::X, Vec3Fx::Y, Vec3Fx::NEG_Z][r as usize / 5 % 3],
                1 => vec(seed, n + 1, 1 << 16),
                _ => middle.sub_sat(from),
            };
            let far = Fx::from_int([3, 12, 60][r as usize / 3 % 3]);
            let Some(ray) = Ray3::new(from, dir, far) else {
                continue;
            };
            let each: Vec<_> = alone
                .iter()
                .map(|m| m.raycast(ray).map(|(_, hit)| hit))
                .collect();
            let nearest = each.iter().flatten().map(|h| h.toi).min();
            let found = mesh.raycast(ray);
            let at = format!("mesh {seed}, ray {r}");
            assert_eq!(found.map(|(_, h)| h.toi), nearest, "{at}");
            match found {
                Some((id, hit)) => {
                    assert_eq!(Some(hit), each[id as usize], "{at}");
                    let same = each.iter().flatten().filter(|h| h.toi == hit.toi);
                    shared += u32::from(same.count() > 1);
                    hits += 1;
                }
                None => misses += 1,
            }
        }
    }
    assert!(hits > 1000 && misses > 300, "{hits} {misses} {shared}");
}
