//! Time the host-side video caption update without audio devices or decoding.
use audio::captions::Captions;
use std::{hint::black_box, time::Instant};

fn main() {
    for (name, count, change) in [
        ("one repeated", 1, false),
        ("three repeated", 3, false),
        ("three changing", 3, true),
        ("32 overlapping", 32, true),
        ("256 overlapping", 256, true),
    ] {
        let cues = [0, 1].map(|phase| {
            (0..count)
                .map(|id| format!("caption number {id} for scene {phase}"))
                .collect::<Vec<_>>()
        });
        let mut c = Captions::default();
        let mut times = Vec::new();
        let iterations = if count < 4 { 50_000 } else { 32_768 / count };
        for round in 0..11 {
            let start = Instant::now();
            for tick in 0..iterations {
                c.set_video(black_box(&cues[usize::from(change && tick % 2 == 1)]));
                black_box(c.shown());
            }
            if round > 1 {
                times.push(start.elapsed().as_secs_f64() * 1e9 / f64::from(iterations));
            }
        }
        times.sort_by(f64::total_cmp);
        println!("{name},{:.2}", times[4]);
    }
}
