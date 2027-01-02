//! Time world steps for separated boxes. Hash every resulting world outside the timed region.
use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use game::StateHasher;
use physics3d::*;
use std::time::Instant;

fn world(count: i32, can_sleep: bool) -> (FixedPhysics3d, Body3dId) {
    let mut cfg = Physics3dConfig::standard(60, WorldPos3::ORIGIN);
    cfg.gravity = Vec3Fx::ZERO;
    let mut w = FixedPhysics3d::new(cfg);
    let mut last = None;
    for i in 0..count {
        let body = w.add_body(Body3dDef {
            kind: BodyKind3d::Dynamic {
                mass: Fx::ONE,
                can_sleep,
                ccd: false,
            },
            pose: Pose3 {
                position: WorldPos3::from_units(
                    Fx::from_int(8 * (i % 64)),
                    Fx::ZERO,
                    Fx::from_int(8 * (i / 64)),
                ),
                rotation: QuatFx::IDENTITY,
            },
            velocity: Velocity3 {
                linear: Vec3Fx::X * Fx::ratio(1, 100),
                angular: Vec3Fx::ZERO,
            },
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
        last = Some(body);
    }
    (w, last.unwrap())
}

#[test]
fn isolated_sleep_thresholds_and_velocity() {
    for enabled in [false, true] {
        let (mut w, id) = world(4, enabled);
        for tick in 1..=31 {
            assert!(w.step_world().is_empty());
            let b = w.body_state(id).unwrap();
            assert_eq!(b.sleeping, enabled && tick >= 30);
            assert_eq!(b.velocity.linear == Vec3Fx::ZERO, b.sleeping);
        }
    }
}

fn main() {
    for count in [128, 1024] {
        for enabled in [false, true] {
            let (mut w, _) = world(count, enabled);
            let mut hash = StateHasher::new();
            let mut times = Vec::new();
            for _ in 0..61 {
                let clock = Instant::now();
                let events = w.step_world();
                times.push(clock.elapsed().as_nanos());
                assert!(events.is_empty());
                w.hash_world(&mut hash);
            }
            times.sort_unstable();
            let h = hash.finish();
            println!(
                "{count},{enabled},{:x}-{:x},{}.{:03},{}.{:03}",
                h.a,
                h.b,
                times[30] / 1000,
                times[30] % 1000,
                times[57] / 1000,
                times[57] % 1000
            );
        }
    }
}
