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
                kind: BodyKind::Static,
                pose: Pose {
                    position: WorldPos::from_units(Fx::from_int(x), Fx::from_int(y)),
                    rotation: Angle(0),
                },
                velocity: Velocity::default(),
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
fn main() {
    for layout in ["horizontal", "vertical", "grid"] {
        let mut w = setup(4096, layout);
        measure(layout, || {
            assert_eq!(w.step(&[]).unwrap().solver.pairs_tested, 0)
        });
    }
}
