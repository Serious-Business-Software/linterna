mod two {
    use physics::*;
    pub fn setup(n: i32, varied: bool) -> Box<dyn PhysicsBackend> {
        let factory = FixedFactory::default();
        let id = factory.id().clone();
        let mut reg = Registry::default();
        reg.register(id.clone(), &factory).unwrap();
        let mut w = reg
            .create(
                &id,
                &PhysicsConfig {
                    gravity: Vec2Fx::ZERO,
                    ..Default::default()
                },
            )
            .unwrap();
        let mut cmds = vec![];
        for i in 0..n {
            let (x, y) = (i % 64 * 3, i / 64 * 3 + 5);
            let body = BodyId(i as u64 + 1);
            cmds.push(PhysicsCommand::InsertBody(
                body,
                BodyDef {
                    kind: BodyKind::Dynamic {
                        mass: Fx::ONE,
                        inertia: Fx::ONE,
                        ccd: false,
                        can_sleep: false,
                    },
                    pose: Pose {
                        position: WorldPos::from_units(Fx::from_int(x), Fx::from_int(y)),
                        rotation: Angle(0),
                    },
                    velocity: Velocity {
                        linear: Vec2Fx::new(
                            if varied && i % 2 != 0 {
                                Fx::ratio(7, 8)
                            } else {
                                Fx::ONE
                            },
                            Fx::ZERO,
                        ),
                        angular: Fx::ZERO,
                    },
                },
            ));
            cmds.push(PhysicsCommand::InsertCollider(
                ColliderId(body.0),
                ColliderDef {
                    body,
                    local_pose: LocalPose::default(),
                    shape: ColliderShape::Convex(ConvexShape::Box {
                        half_extents: Vec2Fx::new(Fx::ONE, Fx::ONE),
                    }),
                    filter: CollisionFilter::ALL,
                    material: Material::default(),
                    kind: ColliderKind::Solid,
                },
            ));
        }
        w.step(&cmds).unwrap();
        w
    }
}
use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use physics3d::*;
fn world(count: i32, shuffled: bool) -> (FixedPhysics3d, Vec<Body3dId>) {
    let mut cfg = Physics3dConfig::standard(60, WorldPos3::ORIGIN);
    cfg.gravity = Vec3Fx::ZERO;
    let mut w = FixedPhysics3d::new(cfg);
    let mut last = Vec::new();
    for i in 0..count {
        let i = if shuffled { i * 73 % count } else { i };
        let body = w.add_body(Body3dDef {
            kind: BodyKind3d::Dynamic {
                mass: Fx::ONE,
                can_sleep: false,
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
                linear: Vec3Fx::X * Fx::ONE,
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
        last.push(body);
    }
    (w, last)
}

fn measure(mut tick: impl FnMut()) {
    for _ in 0..30 {
        tick();
    }
    for _ in 0..120 {
        let t = std::time::Instant::now();
        tick();
        println!("TIME {}", t.elapsed().as_nanos());
    }
}
fn main() {
    let args: Vec<_> = std::env::args().collect();
    let n = args[2].parse::<i32>().unwrap();
    if args[1] == "2" {
        let varied = args.iter().any(|s| s == "varied");
        let mut w = two::setup(n, varied);
        let start = w.body(physics::BodyId(1)).unwrap().pose.position;
        measure(|| {
            std::hint::black_box(w.step(&[]).unwrap());
        });
        for i in 0..n {
            let pos = w.body(physics::BodyId(i as u64 + 1)).unwrap().pose.position;
            let x = fixed::WorldPos::default().delta_to(pos).x.raw() as f64 / 65536.0
                - (i % 64 * 3) as f64;
            assert!((x - 2.516 * if varied && i % 2 != 0 { 0.875 } else { 1.0 }).abs() < 0.005);
        }
        if n > 0 {
            println!(
                "POS {}",
                start
                    .delta_to(w.body(physics::BodyId(1)).unwrap().pose.position)
                    .x
                    .raw()
            );
        }
    } else {
        let shuffled = args.iter().any(|s| s == "shuffled");
        let (mut w, ids) = world(n, shuffled);
        let id = ids[0];
        let start = w.body_state(id).unwrap().pose.position;
        measure(|| {
            std::hint::black_box(w.step_world());
        });
        for (i, id) in ids.iter().enumerate() {
            let i = if shuffled { i * 73 % ids.len() } else { i };
            let pos = w.body_state(*id).unwrap().pose.position;
            let x = WorldPos3::ORIGIN.delta_to(pos).x.raw() as f64 / 65536.0 - (i % 64 * 8) as f64;
            assert!((x - 1.886).abs() < 0.005);
        }
        println!(
            "POS {}",
            start
                .delta_to(w.body_state(id).unwrap().pose.position)
                .x
                .raw()
        );
    }
}
