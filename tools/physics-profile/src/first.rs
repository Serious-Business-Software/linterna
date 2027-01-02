//! Fresh world insertion plus the first command-free step.
use super::*;

#[cfg(target_arch = "wasm32")]
fn timer() -> impl Fn() -> u64 {
    let start = now();
    move || ((now() - start) * 1e6).round() as u64
}
#[cfg(not(target_arch = "wasm32"))]
fn timer() -> impl Fn() -> u64 {
    let start = std::time::Instant::now();
    move || start.elapsed().as_nanos() as u64
}

pub(super) fn first(spin: bool) -> [serde_json::Value; 2] {
    let factory = FixedFactory::default();
    let config = PhysicsConfig {
        gravity: Vec2Fx::new(Fx::ZERO, if spin { Fx::ZERO } else { Fx::from_int(10) }),
        ..Default::default()
    };
    let mut batch = fixture(1024, false);
    for cmd in &mut batch {
        if let PhysicsCommand::InsertBody(id, b) = cmd {
            let i = (id.0 - 1) as i32;
            b.pose.position =
                WorldPos::from_units(Fx::from_int(i % 64 * 4), Fx::from_int(i / 64 * 6));
            if let BodyKind::Dynamic { can_sleep, .. } = &mut b.kind {
                *can_sleep = false;
            }
            if spin {
                b.velocity.angular = Fx::ratio(1, 8);
            }
        }
    }
    let mut total = [0u64; 32];
    let mut first = [0u64; 32];
    let mut hash = 0u64;
    let mut calls = [0usize; 2];
    let mut bytes = [0usize; 2];
    for i in 0..35 {
        let mut world = factory.create(factory.id(), &config).unwrap();
        let initial = ALLOC.stats();
        let elapsed = timer();
        world.step(&batch).unwrap();
        let inserted = ALLOC.stats();
        let step = timer();
        std::hint::black_box(world.step(&[]).unwrap());
        let tick = step();
        let combined = elapsed();
        let end = ALLOC.stats();
        if i >= 3 {
            total[i - 3] = combined;
            first[i - 3] = tick;
            for (k, stats) in [end - initial, end - inserted].iter().enumerate() {
                calls[k] += stats.allocations;
                bytes[k] += stats.bytes_allocated;
            }
        }
        if i == 34 {
            hash = world.snapshot().iter().fold(0u64, |acc, &b| {
                acc.wrapping_mul(257).wrapping_add(u64::from(b))
            });
        }
    }
    [total,first].into_iter().enumerate().map(|(k,mut times)|{
        times.sort_unstable();
        serde_json::json!({"median_ns":(times[15]+times[16])/2,"p99_ns":times[31],"allocations":calls[k],"bytes":bytes[k],"state":hash.to_string()})
    }).collect::<Vec<_>>().try_into().unwrap()
}
