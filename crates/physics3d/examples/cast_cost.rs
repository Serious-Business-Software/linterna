use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use physics3d::*;
use std::hint::black_box;
fn time<T>(n: usize, f: impl Fn() -> T) -> u128 {
    let mut v = [0u128; 7];
    for t in &mut v {
        let s = std::time::Instant::now();
        for _ in 0..n {
            black_box(f());
        }
        *t = s.elapsed().as_nanos() / n as u128;
    }
    v.sort_unstable();
    v[3]
}
fn main() {
    for n in [100, 1000, 10000] {
        let mut w = FixedPhysics3d::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
        for i in 0..n {
            let x = i * 2;
            let body = w.add_body(Body3dDef {
                kind: BodyKind3d::Static,
                pose: Pose3 {
                    position: WorldPos3::from_units(Fx::from_int(x), Fx::from_int(5), Fx::ZERO),
                    rotation: QuatFx::IDENTITY,
                },
                velocity: Velocity3::default(),
            });
            w.add_collider(Collider3dDef {
                body,
                local_pos: Vec3Fx::ZERO,
                local_rot: QuatFx::IDENTITY,
                shape: ColliderShape3d::Convex(geom3d::Convex3::Box3 {
                    half_extents: Vec3Fx::splat(Fx::ONE),
                }),
                filter: CollisionFilter::ALL,
                friction: Fx::ONE,
                restitution: Fx::ZERO,
                is_sensor: false,
            })
            .unwrap();
        }
        let ray = || {
            black_box(&w).raycast(
                WorldPos3::ORIGIN,
                Vec3Fx::new(Fx::ONE, Fx::ZERO, Fx::ZERO),
                Fx::from_int(10),
                CollisionFilter::ALL,
            )
        };
        if std::env::args().any(|s| s == "--rays" || s == "--results") {
            let cases = [
                ("miss", WorldPos3::ORIGIN, Vec3Fx::X),
                ("near", WorldPos3::ORIGIN, Vec3Fx::Y),
                (
                    "diagonal",
                    WorldPos3::ORIGIN,
                    Vec3Fx::new(Fx::ONE, Fx::ONE, Fx::ZERO),
                ),
                (
                    "row",
                    WorldPos3::from_units(Fx::from_int(-2), Fx::from_int(5), Fx::ZERO),
                    Vec3Fx::X,
                ),
            ];
            for (name, origin, dir) in cases {
                let cast = || {
                    black_box(&w).raycast(
                        black_box(origin),
                        dir,
                        Fx::from_int(30),
                        CollisionFilter::ALL,
                    )
                };
                for _ in 0..32 {
                    black_box(cast());
                }
                assert_eq!(cast().is_some(), name != "miss");
                if std::env::args().any(|s| s == "--results") {
                    println!("{n} {name} {:?}", cast());
                } else {
                    println!("{n} {name},{}", time(2000, cast));
                }
            }
            continue;
        }
        let start = std::time::Instant::now();
        for _ in 0..100 {
            assert!(ray().is_none());
        }
        println!(
            "{n} first 100 rays including build {} ns",
            start.elapsed().as_nanos()
        );
        let shape = geom3d::Convex3::Box3 {
            half_extents: Vec3Fx::splat(Fx::ONE),
        };
        let cast = || {
            black_box(&w).shape_cast(
                &shape,
                Pose3 {
                    position: WorldPos3::ORIGIN,
                    rotation: QuatFx::IDENTITY,
                },
                Vec3Fx::new(Fx::from_int(10), Fx::ZERO, Fx::ZERO),
                CollisionFilter::ALL,
            )
        };
        assert!(cast().is_none());
        println!(
            "{n} ray miss {} ns shape miss {} ns",
            time(500, ray),
            time(500, cast)
        );
    }
}

#[test]
fn bounds_distance_agrees_with_full_hits() {
    use fixed::{Aabb3, Ray3};
    let bounds = Aabb3::from_center_half_extents(Vec3Fx::ZERO, Vec3Fx::splat(Fx::ONE));
    for x in -4..=4 {
        for y in -3..=3 {
            let origin = Vec3Fx::new(Fx::from_int(x), Fx::from_int(y), Fx::ZERO);
            for dx in -2..=2 {
                for dy in -2..=2 {
                    for max in [0, 1, 8] {
                        let dir = Vec3Fx::new(Fx::from_int(dx), Fx::from_int(dy), Fx::ZERO);
                        if let Some(ray) = Ray3::new(origin, dir, Fx::from_int(max)) {
                            assert_eq!(
                                ray.aabb_entry(bounds),
                                ray.intersect_aabb(bounds).map(|h| h.toi)
                            );
                        }
                    }
                }
            }
        }
    }
}
