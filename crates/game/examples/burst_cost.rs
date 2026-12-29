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
use fixed::{Fx, WorldPos};
use game::{Emitter, EmitterConfig};
fn main() {
    for cap in [96, 1024, 4096, 8192] {
        let mut e = Emitter::new(
            EmitterConfig {
                cap,
                lifetime: [1, 1],
                spawn_rate: "0".into(),
                ..Default::default()
            },
            WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        )
        .unwrap();
        measure(&format!("burst{cap}"), || {
            e.burst(cap);
            e.tick(1, 2, 3);
            assert_eq!(e.len(), cap as usize);
            black_box(&e);
        });
    }
}
