//! Run with cargo run --release -p devtools --example splat_selection_cost.
//! Pass --dump to compare complete converted outputs across builds.
use devtools::{
    splat_convert::{SplatSettings, convert},
    splat_ply::PlySplat,
};
use std::{hint::black_box, time::Instant};

fn main() {
    let dump = std::env::args().any(|arg| arg == "--dump");
    for (label, keep, levels) in [
        ("top1k", 1024, 32768u32),
        ("ties", 1024, 8),
        ("equal", 1024, 1),
        ("almostAll", 31000, 32768),
        ("uncapped", 32768, 32768),
    ] {
        let splats: Vec<_> = (0..32768u32)
            .map(|i| {
                let rank = (i.wrapping_mul(2654435761) >> 16) % levels;
                PlySplat {
                    pos: [(i % 256) as f32, (i / 256) as f32, 0.0],
                    harmonic: [0.0; 3],
                    opacity: rank as f32 * 4.0 / levels as f32,
                    log_size: [-2.0; 3],
                    turn: [1.0, 0.0, 0.0, 0.0],
                }
            })
            .collect();
        let set = SplatSettings {
            max_splats: keep,
            ..Default::default()
        };
        if dump {
            println!("{:?}", convert(&splats, &set).unwrap());
            continue;
        }
        let mut samples = [0; 3];
        for elapsed in &mut samples {
            let start = Instant::now();
            let result = convert(black_box(&splats), black_box(&set)).unwrap();
            *elapsed = start.elapsed().as_nanos();
            assert_eq!(result.from.iter().flatten().count(), keep);
            black_box(result);
        }
        samples.sort_unstable();
        println!("{label} {} ns", samples[1]);
    }
}
