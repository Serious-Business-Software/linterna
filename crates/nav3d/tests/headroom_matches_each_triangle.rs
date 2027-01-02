//! A floor is kept exactly when no triangle of the mesh, each tried alone, is in the headroom over its middle.

use fixed::{Angle, Fx, Ray3, Vec3Fx, rand, rand_below};
use geom3d::{TriMesh3, ray_triangle, triangle_normal};
use nav3d::{Nav3dError, NavAgent3d, NavMesh3d};

/// Headroom is looked at from this far above a floor, 1/32.
const LIFT: i32 = 2048;
const ONE: i32 = 1 << 16;

fn agent(height: Fx) -> NavAgent3d {
    NavAgent3d {
        radius: Fx::ratio(1, 4),
        height,
        max_slope: Angle::from_degrees(50),
        max_step: Fx::ratio(1, 2),
    }
}

/// An agent no taller than the lift never looks up, so each slope it can walk on is kept.
fn walkable(vertices: &[Vec3Fx], triangles: Vec<[u32; 3]>) -> Result<NavMesh3d, Nav3dError> {
    let Ok(mesh) = TriMesh3::build(vertices.to_vec(), triangles) else {
        return Err(Nav3dError::NoWalkableSurfaces);
    };
    NavMesh3d::from_trimesh(&mesh, &agent(Fx(LIFT)), &[])
}

#[derive(Default)]
struct Seen {
    kept: u32,
    blocked: u32,
    /// Blocked by a triangle that starts right where the look up does, at the top of the mesh.
    at_the_top: u32,
    above_all: u32,
}

fn check(vertices: &[Vec3Fx], triangles: &[[u32; 3]], height: Fx, seen: &mut Seen, at: &str) {
    let corners = |t: [u32; 3]| t.map(|i| vertices[i as usize]);
    let top = triangles
        .iter()
        .flat_map(|&t| corners(t))
        .map(|v| v.y)
        .max()
        .unwrap();
    let mut open = Vec::new();
    for &t in triangles {
        let Ok(alone) = walkable(vertices, vec![t]) else {
            continue;
        };
        let middle = alone.polys()[0].center;
        let origin = Vec3Fx::new(middle.x, middle.y.add_sat(Fx(LIFT)), middle.z);
        let ray = (height > Fx(LIFT))
            .then(|| Ray3::new(origin, Vec3Fx::Y, height.sub_sat(Fx(LIFT))).unwrap());
        let hits: Vec<Fx> = triangles
            .iter()
            .filter_map(|&o| {
                let pts = corners(o);
                ray_triangle(ray?, pts, triangle_normal(pts).unwrap()).map(|h| h.toi)
            })
            .collect();
        seen.above_all += u32::from(origin.y > top);
        if hits.is_empty() {
            seen.kept += 1;
            open.push(t);
        } else {
            seen.blocked += 1;
            seen.at_the_top += u32::from(origin.y == top && hits.contains(&Fx::ZERO));
        }
    }
    let want = walkable(vertices, open);
    let mesh = TriMesh3::build(vertices.to_vec(), triangles.to_vec()).unwrap();
    let got = NavMesh3d::from_trimesh(&mesh, &agent(height), &[]);
    match (got, want) {
        (Ok(got), Ok(want)) => assert_eq!(got.polys(), want.polys(), "{at}"),
        (got, want) => assert_eq!(got.err(), want.err(), "{at}"),
    }
}

/// Rough ground of 5 by 5 cells, flat where `rough` is 0, with quads over it and under it.
fn scene(seed: u32, base: i32, rough: u32) -> (Vec<Vec3Fx>, Vec<[u32; 3]>) {
    let r = |n, k, below| rand_below(rand(seed, n, k, 5), below) as i32;
    // Nothing may pass the end of the number range.
    let vertex = |x, y: i64, z| Vec3Fx::new(Fx(x), Fx(y.min(i64::from(i32::MAX)) as i32), Fx(z));
    let (mut vs, mut ts) = (Vec::new(), Vec::new());
    for i in 0..36 {
        let y = i64::from(base) + i64::from(r(i, 0, rough + 1));
        vs.push(vertex(i as i32 % 6 * ONE, y, i as i32 / 6 * ONE));
    }
    for i in 0..25 {
        let k = i + i / 5;
        ts.extend([[k, k + 6, k + 1], [k + 1, k + 6, k + 7]]);
    }
    for n in 100..100 + rand_below(rand(seed, 99, 0, 5), 6) {
        let over = match r(n, 1, 6) {
            0 | 1 => LIFT,
            2 => LIFT - 1,
            3 => LIFT + 1,
            4 => -ONE,
            _ => r(n, 2, 3 * ONE as u32),
        };
        let (x, z, w) = (r(n, 3, 5) * ONE, r(n, 4, 5) * ONE, (1 + r(n, 5, 3)) * ONE);
        let y = i64::from(base) + i64::from(over);
        let k = vs.len() as u32;
        vs.extend([(0, 0), (0, w), (w, w), (w, 0)].map(|(a, b)| vertex(x + a, y, z + b)));
        // Seen from above or from below.
        ts.extend(if r(n, 6, 2) == 0 {
            [[k, k + 1, k + 2], [k, k + 2, k + 3]]
        } else {
            [[k, k + 2, k + 1], [k, k + 3, k + 2]]
        });
    }
    (vs, ts)
}

#[test]
fn floors_are_kept_when_no_triangle_is_over_them() {
    let mut seen = Seen::default();
    for seed in 0..120 {
        let rough = [0, 0, 3000, ONE as u32][seed as usize % 4];
        let (vs, ts) = scene(seed, (seed as i32 % 5 - 2) * 7 * ONE, rough);
        for raw in [1, LIFT, LIFT + 1, 2 * LIFT, ONE, 2 * ONE, i32::MAX] {
            check(
                &vs,
                &ts,
                Fx(raw),
                &mut seen,
                &format!("{seed}, height {raw}"),
            );
        }
    }
    assert!(seen.kept > 10_000 && seen.blocked > 1000, "{}", seen.kept);
    assert!(seen.at_the_top > 100, "{}", seen.at_the_top);
    assert!(seen.above_all > 1000, "{}", seen.above_all);
}

#[test]
fn floors_at_the_ends_of_the_number_range_are_kept_alike() {
    let mut seen = Seen::default();
    for seed in 0..40 {
        // From the very top, where the look up starts inside the floor, to where it just fits.
        for down in [0, 1, LIFT - 1, LIFT, LIFT + 1, ONE] {
            let (vs, ts) = scene(seed, i32::MAX - down, 0);
            check(&vs, &ts, Fx(ONE), &mut seen, &format!("{seed}, {down}"));
        }
        let (vs, ts) = scene(seed, i32::MIN + ONE, 2000);
        check(&vs, &ts, Fx(ONE), &mut seen, &format!("{seed}, lowest"));
    }
    assert!(seen.kept > 1000 && seen.at_the_top > 1000, "{}", seen.kept);
}
