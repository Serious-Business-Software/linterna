use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::Convex3;
use physics3d::*;

#[test]
fn swept_candidates_match_exhaustive_pairs() {
    for count in [1, 15, 16, 17, 32, 64, 128] {
        let mut w = FixedPhysics3d::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
        let mut all = Vec::new();
        let dt = Fx::ratio(1, 8);
        for i in 0..count + 64 {
            let dynamic = i < count || i % 3 == 1;
            let ccd = i < count;
            let sensor = i >= count && i % 7 == 0;
            let layer = if i % 5 == 0 { 2 } else { 1 };
            let kind = if dynamic {
                BodyKind3d::Dynamic {
                    mass: Fx::ONE,
                    ccd,
                    can_sleep: false,
                }
            } else {
                BodyKind3d::Static
            };
            let x = i * 13 % 41 - 20;
            let y = i * 7 % 9 - 4;
            let speed = if dynamic { i * 11 % 15 - 7 } else { 0 };
            let body = w.add_body(Body3dDef {
                kind,
                pose: Pose3 {
                    position: WorldPos3::from_units(Fx::from_int(x), Fx::from_int(y), Fx::ZERO),
                    rotation: QuatFx::IDENTITY,
                },
                velocity: Velocity3 {
                    linear: Vec3Fx::X.scale(Fx::from_int(speed * 8)),
                    ..Default::default()
                },
            });
            let cid = w
                .add_collider(Collider3dDef {
                    body,
                    local_pos: Vec3Fx::ZERO,
                    local_rot: QuatFx::IDENTITY,
                    shape: ColliderShape3d::Convex(Convex3::Box3 {
                        half_extents: Vec3Fx::ONE,
                    }),
                    filter: CollisionFilter {
                        layers: layer,
                        mask: layer,
                    },
                    friction: Fx::ONE,
                    restitution: Fx::ZERO,
                    is_sensor: sensor,
                })
                .unwrap();
            all.push((cid, x, y, speed, dynamic, ccd, sensor, layer));
        }
        let mut expected = Vec::new();
        let mut plain = Vec::new();
        for &(a, x, y, v, d, c, s, l) in &all {
            for &(b, u, t, z, m, h, r, k) in &all {
                if a >= b || l != k || (y - t).abs() > 2 {
                    continue;
                }
                if (x - u).abs() <= 2 && (d || m || s || r) {
                    plain.push((a, b));
                }
                if (c || h)
                    && !s
                    && !r
                    && v != z
                    && x.min(x + v) <= u.max(u + z) + 2
                    && u.min(u + z) <= x.max(x + v) + 2
                {
                    expected.push((a, b));
                }
            }
        }
        let mut seen = Vec::new();
        w.visit_ccd_pairs(dt, |a, b| seen.push((a, b)));
        assert_eq!(seen, expected);
        assert_eq!(w.broadphase_pairs(), plain);
    }
}

#[test]
fn tied_impacts_and_save_match_the_small_scene() {
    let run = |count, restore| {
        let mut w = FixedPhysics3d::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
        let car = Vehicle3d::add_chassis(
            &mut w,
            Pose3 {
                position: WorldPos3::ORIGIN,
                rotation: QuatFx::IDENTITY,
            },
        )
        .unwrap();
        w.set_body_velocity(
            car,
            Velocity3 {
                linear: Vec3Fx::NEG_Z.scale(Fx::from_int(90)),
                ..Default::default()
            },
        );
        for _ in 0..2 {
            let wall = w.add_body(Body3dDef {
                kind: BodyKind3d::Static,
                pose: Pose3 {
                    position: WorldPos3::ORIGIN.offset(Vec3Fx::NEG_Z.scale(Fx::from_int(3))),
                    rotation: QuatFx::IDENTITY,
                },
                velocity: Velocity3::default(),
            });
            w.add_collider(Collider3dDef {
                body: wall,
                local_pos: Vec3Fx::ZERO,
                local_rot: QuatFx::IDENTITY,
                shape: ColliderShape3d::Convex(Convex3::Box3 {
                    half_extents: Vec3Fx::new(Fx::ONE, Fx::ONE, Fx::ratio(1, 4)),
                }),
                filter: CollisionFilter::ALL,
                friction: Fx::ZERO,
                restitution: Fx::ZERO,
                is_sensor: false,
            })
            .unwrap();
        }
        for i in 1..count {
            Vehicle3d::add_chassis(
                &mut w,
                Pose3 {
                    position: WorldPos3::ORIGIN.offset(Vec3Fx::X.scale(Fx::from_int(4 * i))),
                    rotation: QuatFx::IDENTITY,
                },
            )
            .unwrap();
        }
        if restore {
            w = serde_json::from_slice(&serde_json::to_vec(&w).unwrap()).unwrap();
        }
        let mut pairs = Vec::new();
        w.visit_ccd_pairs(Fx::ratio(1, 60), |a, b| pairs.push((a, b)));
        assert_eq!(pairs.len(), 2);
        let events = w.step();
        assert!(!events.is_empty());
        (pairs, events, w.body_state(car))
    };
    let small = run(1, false);
    for n in [16, 17, 32, 64, 128] {
        assert_eq!(small, run(n, false));
        assert_eq!(small, run(n, true));
    }
}
