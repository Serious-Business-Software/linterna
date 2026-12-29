//! Median tick time for separated boxes, both across cell boundaries and inside cells.
use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use physics3d::*;
use std::{hint::black_box, time::Instant};
fn main() {
    for (offset, mixed) in [(0, false), (2, false), (0, true)] {
        let mut w = FixedPhysics3d::new(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
        for i in 0..4096 {
            let kind = if mixed && i % 16 == 0 {
                BodyKind3d::Dynamic {
                    mass: Fx::ONE,
                    ccd: false,
                    can_sleep: false,
                }
            } else {
                BodyKind3d::Static
            };
            let body = w.add_body(Body3dDef {
                kind,
                pose: Pose3 {
                    position: WorldPos3::from_units(
                        Fx::from_int(offset + 8 * (i % 64)),
                        Fx::from_int(offset),
                        Fx::from_int(offset + 8 * (i / 64)),
                    ),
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
        let mut times = [0u128; 15];
        for t in &mut times {
            let s = Instant::now();
            black_box(w.step_world());
            *t = s.elapsed().as_nanos();
        }
        times.sort_unstable();
        println!(
            "4096 boxes, offset {offset}, mixed {mixed}, {} ns/tick",
            times[7]
        );
    }
}
