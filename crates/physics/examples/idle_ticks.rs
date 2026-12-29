//! Isolate tick overhead with an unchanged topology and no contacts.
use physics::*;
use std::sync::Arc;
fn main() {
    let mut world = PhysicsWorld::new(
        Arc::new(FixedFactory::default()),
        fixed_backend_id_latest(),
        PhysicsConfig::default(),
    )
    .unwrap();
    let setup = (1..=2000)
        .map(|i| {
            PhysicsCommand::InsertBody(
                BodyId(i),
                BodyDef {
                    kind: BodyKind::Static,
                    pose: Pose::default(),
                    velocity: Velocity::default(),
                },
            )
        })
        .collect::<Vec<_>>();
    world.step(&setup).unwrap();
    let mut times = [0u128; 9];
    for t in &mut times {
        let start = std::time::Instant::now();
        for _ in 0..100 {
            std::hint::black_box(world.step(&[]).unwrap());
        }
        *t = start.elapsed().as_nanos() / 100;
    }
    times.sort_unstable();
    println!(
        "2000 static bodies, median ns/tick {} at tick {}",
        times[4],
        world.tick()
    );
}
