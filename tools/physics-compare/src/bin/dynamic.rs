//! Matched by project/dynamic.gd. Run with a case name and optional --dump.
use physics::*;
use std::{io::Write, time::Instant};
const N: usize = 1024;

fn insert(batch: &mut Vec<PhysicsCommand>, id: u64, slot: usize, mode: &str) {
    let body = BodyId(id);
    let floor = slot >= N;
    let x = if floor { 126 } else { (slot % 64) as i32 * 4 };
    let row = if floor { slot - N } else { slot / 64 };
    let y = Fx::from_int(row as i32 * 6).add(if floor { Fx::ratio(199, 100) } else { Fx::ZERO });
    let velocity = Velocity {
        linear: if floor || mode == "contacts" {
            Vec2Fx::ZERO
        } else {
            Vec2Fx::new(
                if mode == "slide" {
                    Fx::ratio(1, 4)
                } else {
                    Fx::ONE
                },
                Fx::ZERO,
            )
        },
        angular: if mode == "rotate" {
            Fx::ratio(1, 8)
        } else {
            Fx::ZERO
        },
    };
    batch.push(PhysicsCommand::InsertBody(
        body,
        BodyDef {
            kind: if floor {
                BodyKind::Static
            } else {
                BodyKind::Dynamic {
                    mass: Fx::ONE,
                    inertia: Fx::ONE,
                    ccd: false,
                    can_sleep: false,
                }
            },
            pose: Pose {
                position: WorldPos::from_units(Fx::from_int(x), y),
                rotation: Angle(0),
            },
            velocity,
        },
    ));
    batch.push(PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body,
            local_pose: LocalPose::default(),
            shape: ColliderShape::Convex(ConvexShape::Box {
                half_extents: Vec2Fx::new(if floor { Fx::from_int(128) } else { Fx::ONE }, Fx::ONE),
            }),
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind: ColliderKind::Solid,
        },
    ));
}

fn main() {
    let mode = std::env::args().nth(1).unwrap();
    let dump = std::env::args().any(|a| a == "--dump");
    let mut config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..Default::default()
    };
    if matches!(mode.as_str(), "gravity" | "contacts" | "slide") {
        config.gravity.y = Fx::from_int(10);
    }
    let factory = FixedFactory::default();
    let mut w = factory.create(factory.id(), &config).unwrap();
    let mut batch = Vec::new();
    let mut ids: Vec<_> = (1..=N as u64).collect();
    for i in 0..N + if matches!(mode.as_str(), "contacts" | "slide") {
        16
    } else {
        0
    } {
        insert(&mut batch, i as u64 + 1, i, &mode);
    }
    w.step(&batch).unwrap();
    let mut times = Vec::with_capacity(150);
    let mut min_rows = u32::MAX;
    for tick in 0..150 {
        let clock = Instant::now();
        batch.clear();
        if mode == "churn" {
            for j in tick * 16..tick * 16 + 16 {
                let slot = j % N;
                let old = ids[slot];
                batch.push(PhysicsCommand::RemoveCollider(ColliderId(old)));
                batch.push(PhysicsCommand::RemoveBody(BodyId(old)));
                ids[slot] = (N + 1 + j) as u64;
                insert(&mut batch, ids[slot], slot, &mode);
            }
        }
        let result = w.step(&batch).unwrap();
        times.push(clock.elapsed().as_nanos());
        if tick >= 30 {
            min_rows = min_rows.min(result.solver.awake_rows);
        }
        if dump {
            let mut out = std::io::stdout().lock();
            out.write_all(&w.snapshot()).unwrap();
            writeln!(out, "{result:?}").unwrap();
        }
    }
    for (i, id) in ids.into_iter().enumerate() {
        let s = w.body(BodyId(id)).unwrap();
        let d = WorldPos::from_units(
            Fx::from_int((i % 64) as i32 * 4),
            Fx::from_int((i / 64) as i32 * 6),
        )
        .delta_to(s.pose.position);
        let x = d.x.raw() as f64 / 65536.;
        let y = d.y.raw() as f64 / 65536.;
        let expected = match mode.as_str() {
            "contacts" => 0.,
            "slide" => 151. / 240.,
            "churn" => (((149 + 64 - i / 16) % 64) + 1) as f64 / 60.,
            _ => 151. / 60.,
        };
        assert!((x - expected).abs() < 0.005, "{i} x {x} wanted {expected}");
        match mode.as_str() {
            "gravity" => assert!((y - 151. * 152. * 5. / 3600.).abs() < 0.03, "y {y}"),
            "contacts" | "slide" => assert!(y.abs() < 0.1, "y {y}"),
            "rotate" => {
                assert!((s.pose.rotation.0 as f64 / 4294967296. - 151. / 480.).abs() < 0.0001)
            }
            "churn" => assert_eq!(y, 0.),
            _ => panic!("unknown case"),
        }
    }
    // A single cached step can be below the hardware timer resolution.
    if std::env::args().any(|arg| arg == "--batch") {
        assert_eq!(mode, "contacts");
        let start = Instant::now();
        for _ in 0..100_000 {
            std::hint::black_box(w.step(&[]).unwrap());
        }
        println!("BATCH {}", start.elapsed().as_nanos());
        return;
    }
    if !dump {
        println!("ROWS {min_rows}");
        for t in times {
            println!("TIME {t}");
        }
    }
}
