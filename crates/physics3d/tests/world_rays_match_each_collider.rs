//! A ray through a world finds the nearest of what it finds with each collider alone.

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3, rand, rand_below};
use geom3d::{Convex3, TriMesh3};
use physics3d::*;

const COLLIDERS: u32 = 30;

fn num(seed: u32, n: u32, reach: i32) -> Fx {
    Fx(rand_below(rand(seed, 3, n, 7), 2 * reach as u32) as i32 - reach)
}

fn vec(seed: u32, n: u32, reach: i32) -> Vec3Fx {
    Vec3Fx::new(
        num(seed, 3 * n, reach),
        num(seed, 3 * n + 1, reach),
        num(seed, 3 * n + 2, reach),
    )
}

fn shape(seed: u32, n: u32) -> ColliderShape3d {
    let size = Fx::ONE.add(num(seed, 3 * n, 1 << 15));
    ColliderShape3d::Convex(match n % 4 {
        0 => Convex3::Box3 {
            half_extents: Vec3Fx::new(size, Fx::ONE, Fx::ratio(1, 2)),
        },
        1 => Convex3::Sphere { radius: size },
        2 => Convex3::CapsuleY {
            half_height: size,
            radius: Fx::ratio(1, 2),
        },
        _ => {
            let p = |x, y, z| Vec3Fx::new(Fx::from_int(x), Fx::from_int(y), Fx::from_int(z));
            let points = vec![p(-1, 0, -1), p(1, 0, -1), p(0, 0, 1), p(0, 2, 0)];
            let faces = vec![[0, 1, 2], [0, 3, 1], [1, 3, 2], [2, 3, 0]];
            return ColliderShape3d::TriMesh(TriMesh3::build(points, faces).unwrap());
        }
    })
}

/// Collider `n` is on layer `n` alone, so a ray may ask for one of them. The sensors must never be found.
fn world(seed: u32) -> FixedPhysics3d {
    // Far from the zero point for some, so positions go through the origin of the world.
    let origin = WorldPos3::from_units(Fx::from_int(seed as i32 % 3 * 5000), Fx::ZERO, Fx::ZERO);
    let mut w = FixedPhysics3d::new(Physics3dConfig::standard(60, origin));
    for n in 0..COLLIDERS {
        let turn = Angle::from_degrees(if n % 3 == 0 { 0 } else { 17 * n as i32 });
        let body = w.add_body(Body3dDef {
            kind: BodyKind3d::Static,
            pose: Pose3 {
                position: origin.offset(vec(seed, 10 * n, 4 << 16)),
                rotation: QuatFx::from_axis_angle(Vec3Fx::ONE, turn),
            },
            velocity: Velocity3::default(),
        });
        w.add_collider(Collider3dDef {
            body,
            local_pos: vec(seed, 10 * n + 1, 1 << 15),
            local_rot: QuatFx::IDENTITY,
            shape: shape(seed, 10 * n + n % 4),
            filter: CollisionFilter {
                layers: 1 << n,
                mask: u32::MAX,
            },
            friction: Fx::ZERO,
            restitution: Fx::ZERO,
            is_sensor: n % 10 == 9,
        })
        .unwrap();
    }
    w
}

#[test]
fn a_world_gives_the_nearest_of_its_colliders() {
    let (mut hits, mut misses, mut behind) = (0, 0, 0);
    for seed in 0..30 {
        let w = world(seed);
        let only = |mask| CollisionFilter {
            layers: u32::MAX,
            mask,
        };
        for r in 0..120 {
            let n = 2000 + 4 * r;
            // From outside, and from the middle, where many start inside a box or a shape.
            let from = vec(seed, n, [9, 4][r as usize % 2] << 16);
            let origin = w.config().origin.offset(from);
            let dir = match r % 4 {
                0 => [Vec3Fx::X, Vec3Fx::Y, Vec3Fx::NEG_Z, Vec3Fx::ZERO][r as usize / 4 % 4],
                1 => from.neg(),
                _ => vec(seed, n + 1, 1 << 16),
            };
            let far = Fx::from_int([2, 9, 50][r as usize / 2 % 3]);
            let each: Vec<WorldRayHit3> = (0..COLLIDERS)
                .filter_map(|k| w.raycast(origin, dir, far, only(1 << k)))
                .collect();
            // Of several at the same distance, the first collider counts.
            let want = each
                .iter()
                .copied()
                .min_by_key(|h| (h.distance, h.collider));
            let found = w.raycast(origin, dir, far, only(u32::MAX));
            assert_eq!(found, want, "world {seed}, ray {r}");
            hits += u32::from(found.is_some());
            misses += u32::from(found.is_none());
            behind += u32::from(each.len() > 1);
            if let Some(h) = found {
                assert_ne!((h.collider.0 - 1) % 10, 9, "a sensor was hit");
            }
        }
    }
    assert!(hits > 800 && misses > 300, "{hits} {misses} {behind}");
    assert!(behind > 300, "{behind} rays with more than one");
}
