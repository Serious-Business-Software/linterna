use std::{hint::black_box, time::Instant};
fn measure<T>(label: &str, mut f: impl FnMut() -> T) {
    black_box(f());
    let mut times = [0u128; 9];
    for t in &mut times {
        let s = Instant::now();
        black_box(f());
        *t = s.elapsed().as_nanos();
    }
    times.sort_unstable();
    println!("{label} {} ns", times[4]);
}
use physics::*;
fn setup(n: i32, layout: &str) -> Box<dyn PhysicsBackend> {
    let factory = FixedFactory::default();
    let id = factory.id().clone();
    let mut reg = Registry::default();
    reg.register(id.clone(), &factory).unwrap();
    let mut w = reg.create(&id, &PhysicsConfig::default()).unwrap();
    let mut cmds = vec![];
    for i in 0..n {
        let (x, y) = match layout {
            "horizontal" => (i * 3, 5),
            "vertical" => (0, i * 3 + 5),
            _ => (i % 64 * 3, i / 64 * 3 + 5),
        };
        let body = BodyId(i as u64 + 1);
        cmds.push(PhysicsCommand::InsertBody(
            body,
            BodyDef {
                kind: BodyKind::Dynamic {
                    mass: Fx::ONE,
                    inertia: Fx::ONE,
                    ccd: false,
                    can_sleep: true,
                },
                pose: Pose {
                    position: WorldPos::from_units(Fx::from_int(x), Fx::from_int(y)),
                    rotation: Angle(0),
                },
                velocity: Velocity::default(),
            },
        ));
    }
    w.step(&cmds).unwrap();
    w
}
fn main() {
    for n in [256, 1024, 4096] {
        let mut w = setup(n, "grid");
        if std::env::args().any(|arg| arg == "--snapshots") {
            use std::io::Write;
            for _ in 0..10 {
                w.step(&[]).unwrap();
                std::io::stdout().write_all(&w.snapshot()).unwrap();
            }
            continue;
        }
        measure(&format!("{n} independent bodies"), || w.step(&[]).unwrap());
    }
}

#[test]
fn independent_sleep_preserves_wake_and_disabled_bodies() {
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..PhysicsConfig::default()
    };
    let factory = FixedFactory::default();
    let mut reg = Registry::default();
    reg.register(factory.id().clone(), &factory).unwrap();
    let mut w = reg.create(factory.id(), &config).unwrap();
    let add = |id, can_sleep| {
        PhysicsCommand::InsertBody(
            BodyId(id),
            BodyDef {
                kind: BodyKind::Dynamic {
                    mass: Fx::ONE,
                    inertia: Fx::ONE,
                    ccd: false,
                    can_sleep,
                },
                pose: Pose::default(),
                velocity: Velocity::default(),
            },
        )
    };
    w.step(&[add(1, true), add(2, false)]).unwrap();
    for _ in 1..config.sleep.consecutive_ticks {
        assert!(!w.body(BodyId(1)).unwrap().sleeping);
        w.step(&[]).unwrap();
    }
    assert!(w.body(BodyId(1)).unwrap().sleeping);
    assert!(!w.body(BodyId(2)).unwrap().sleeping);
    w.step(&[PhysicsCommand::SetVelocity(
        BodyId(1),
        Velocity {
            angular: Fx::ONE,
            ..Velocity::default()
        },
    )])
    .unwrap();
    assert!(!w.body(BodyId(1)).unwrap().sleeping);
}
