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
    for n in [256, 1024, 4096] {
        let mut w = setup(n, "grid");
        let filter = QueryFilter {
            collision: CollisionFilter::ALL,
            exclude_body: None,
            include_sensors: false,
            include_one_way: false,
        };
        let ray = |world: &dyn PhysicsBackend| {
            world
                .raycast(
                    WorldPos::default(),
                    Vec2Fx::new(Fx::from_int(10), Fx::ZERO),
                    filter,
                )
                .unwrap()
        };
        measure(&format!("{n} ten misses"), || {
            for _ in 0..10 {
                assert!(ray(black_box(&*w)).is_none());
            }
        });
        let mut times = [0u128; 9];
        for t in &mut times {
            w.step(&[]).unwrap();
            let s = Instant::now();
            assert!(ray(&*w).is_none());
            *t = s.elapsed().as_nanos();
        }
        times.sort_unstable();
        println!("{n} cold {} ns", times[4]);
    }
}
