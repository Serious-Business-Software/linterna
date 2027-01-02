//! Run with cargo run --release -p physics3d --example vehicle_cost.
//! Append -- fleets for tiled track scaling, including the sparse cutoff.
//! Timing stays in this headless harness, outside the simulated ticks.
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::{Convex3, HeightField3};
use physics3d::*;
use std::{hint::black_box, time::Instant};

fn median(n: usize, mut sample: impl FnMut()) -> u128 {
    let mut times = [0; 9];
    sample();
    for value in &mut times {
        let start = Instant::now();
        for _ in 0..n {
            sample();
        }
        *value = start.elapsed().as_nanos() / n as u128;
    }
    times.sort_unstable();
    times[4]
}

fn scene(name: &str, fleet: i32) -> (FixedPhysics3d, Vec<Body3dId>) {
    let mut w = FixedPhysics3d::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let rotation = QuatFx::from_axis_angle(
        Vec3Fx::X,
        Angle::from_degrees(if name == "ramp" { 12 } else { 0 }),
    );
    let mut ids = Vec::new();
    let count = if fleet > 0 {
        fleet
    } else if name == "fleet" {
        8
    } else {
        1
    };
    for i in 0..if name == "tiles" { 256 } else { count } {
        let at = if fleet > 0 {
            WorldPos3::from_units(Fx::from_int(i % 16 * 8), Fx::ZERO, Fx::from_int(i / 16 * 8))
        } else {
            WorldPos3::ORIGIN.offset(Vec3Fx::X.scale(Fx::from_int(i * 8)))
        };
        let (shape, offset) = if name == "field" {
            let heights = (0..25)
                .flat_map(|z| [Fx::ratio((z % 6 - 3_i32).abs(), 16); 9])
                .collect();
            (
                ColliderShape3d::HeightField(
                    HeightField3::new_positive_z(9, 25, Fx::ONE, heights).unwrap(),
                ),
                Vec3Fx::new(Fx::from_int(-4), Fx::ZERO, Fx::from_int(-12)),
            )
        } else {
            (
                ColliderShape3d::Convex(Convex3::Box3 {
                    half_extents: Vec3Fx::new(
                        Fx::from_int(4),
                        Fx::ONE,
                        Fx::from_int(if fleet > 0 { 4 } else { 12 }),
                    ),
                }),
                rotation.rotate(-Vec3Fx::Y),
            )
        };
        let floor = w.add_body(Body3dDef {
            kind: BodyKind3d::Static,
            pose: Pose3 {
                position: at.offset(offset),
                rotation,
            },
            velocity: Velocity3::default(),
        });
        w.add_collider(Collider3dDef {
            body: floor,
            local_pos: Vec3Fx::ZERO,
            local_rot: QuatFx::IDENTITY,
            shape,
            filter: CollisionFilter::ALL,
            friction: Fx::ONE,
            restitution: Fx::ZERO,
            is_sensor: false,
        })
        .unwrap();
        if i < count {
            let y = if name == "air" {
                Fx::from_int(10)
            } else {
                Fx::ratio(7, 10)
            };
            let id = Vehicle3d::add_chassis(
                &mut w,
                Pose3 {
                    position: at.offset(rotation.rotate(Vec3Fx::new(
                        Fx::ZERO,
                        y,
                        Fx::from_int(if fleet > 0 { 40 } else { 5 }),
                    ))),
                    rotation,
                },
            )
            .unwrap();
            w.set_body_velocity(
                id,
                Velocity3 {
                    linear: rotation.rotate(Vec3Fx::NEG_Z.scale(Fx::from_int(if fleet > 0 {
                        36
                    } else {
                        12
                    }))),
                    ..Default::default()
                },
            );
            ids.push(id);
        }
    }
    (w, ids)
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("fleets") {
        return fleets();
    }
    println!(
        "Median ns per car. Microbenchmarks use a warm world. Tick includes drive, step and fresh poses."
    );
    for name in ["flat", "ramp", "field", "air", "fleet", "tiles"] {
        let (base, ids) = scene(name, 0);
        let mut w = base.clone();
        let car = Vehicle3d::default();
        let id = ids[0];
        let mut state = Vehicle3dState::default();
        let body = w.body_state(id).unwrap();
        let input = Driver3d {
            steer: Fx::ratio(1, 5),
            throttle: Fx::ratio(1, 2),
            ..Default::default()
        };
        let pose = body.pose;
        let origins = car
            .mounts
            .map(|m| pose.position.offset(pose.rotation.rotate(m)));
        let down = pose.rotation.rotate(-Vec3Fx::Y);
        let rays = median(1500, || {
            black_box(origins.map(|o| w.raycast(o, down, car.radius + car.travel, car.road)));
        });
        let batch = median(1500, || {
            black_box(w.raycast_parallel(origins, down, car.radius + car.travel, car.road));
        });
        let drive = median(1500, || {
            w.set_body_velocity(id, body.velocity);
            black_box(
                black_box(&car)
                    .drive(&mut w, id, &mut state, input)
                    .unwrap(),
            );
        });
        let hits = car.drive(&mut w, id, &mut state, input).unwrap();
        let draw = median(1500, || {
            black_box(
                black_box(&car)
                    .wheel_poses(&w, id, black_box(&state), input.steer)
                    .unwrap(),
            );
        });
        let reuse = median(1500, || {
            black_box(black_box(&car).poses_from_contacts(
                pose,
                black_box(&hits),
                black_box(&state),
                input.steer,
            ));
        });
        let pairs = median(if name == "tiles" { 12 } else { 200 }, || {
            black_box(w.broadphase_pairs());
        }) / ids.len() as u128;
        let mut hash = game::StateHasher::new();
        let mut times = [0; 9];
        for time in &mut times {
            let mut world = base.clone();
            let mut states = vec![Vehicle3dState::default(); ids.len()];
            let start = Instant::now();
            for _ in 0..48 {
                for (&key, s) in ids.iter().zip(&mut states) {
                    black_box(car.drive(&mut world, key, s, input).unwrap());
                }
                black_box(world.step());
                for (&key, s) in ids.iter().zip(&states) {
                    black_box(car.wheel_poses(&world, key, s, input.steer).unwrap());
                }
            }
            *time = start.elapsed().as_nanos() / (48 * ids.len() as u128);
            world.hash_into(&mut hash);
            for s in states {
                s.hash_into(&mut hash);
            }
        }
        times.sort_unstable();
        println!(
            "{name:6} rays {rays:5} batch {batch:5} drive {drive:5} poses {draw:5} reuse {reuse:5} pairs {pairs:6} tick {:6} {:?}",
            times[4],
            hash.finish()
        );
    }
}

// Fixed 16 by 16 track. Each row starts five tiles from the end of the track.
fn fleets() {
    println!("cars   pairs_ns   step_ns   tick_ns   ns/car   hash");
    for count in [15, 16, 17, 32, 64, 128] {
        let (base, ids) = scene("tiles", count);
        let pairs = median(8, || {
            black_box(base.broadphase_pairs());
        });
        let mut ticks = [0; 7];
        let mut steps = [0; 7];
        let mut hash = game::StateHasher::new();
        let car = Vehicle3d::default();
        for (tick, step) in ticks.iter_mut().zip(&mut steps) {
            let mut w = base.clone();
            let mut states = vec![Vehicle3dState::default(); ids.len()];
            let start = Instant::now();
            for _ in 0..32 {
                for (&id, state) in ids.iter().zip(&mut states) {
                    let wheels = car.drive(&mut w, id, state, Driver3d::default()).unwrap();
                    assert!(wheels.iter().all(|s| s.ground.is_some()));
                }
                let before = Instant::now();
                black_box(w.step());
                *step += before.elapsed().as_nanos();
                for (&id, state) in ids.iter().zip(&states) {
                    black_box(car.wheel_poses(&w, id, state, Fx::ZERO).unwrap());
                }
            }
            *tick = start.elapsed().as_nanos() / 32;
            *step /= 32;
            w.hash_into(&mut hash);
            for s in states {
                s.hash_into(&mut hash);
            }
        }
        ticks.sort_unstable();
        steps.sort_unstable();
        println!(
            "{count:4} {pairs:10} {:9} {:9} {:8} {:?}",
            steps[3],
            ticks[3],
            ticks[3] / count as u128,
            hash.finish()
        );
    }
}
