//! Median release time for a square map of unit-height tiles.
use fixed::Fx;
use std::{hint::black_box, time::Instant};
use world::{IsoBox, IsoGrid, TileCoord, iso_depth_order};
fn main() {
    let grid = IsoGrid::new(Fx::from_int(2), Fx::ONE);
    for width in [16, 32, 64] {
        let boxes = (0..width * width)
            .map(|i| {
                IsoBox::tile(
                    TileCoord {
                        x: i % width,
                        y: i / width,
                    },
                    Fx::ZERO,
                    Fx::ONE,
                )
            })
            .collect::<Vec<_>>();
        let mut samples = [0u128; 15];
        for t in &mut samples {
            let start = Instant::now();
            black_box(iso_depth_order(grid, black_box(&boxes)));
            *t = start.elapsed().as_nanos();
        }
        samples.sort_unstable();
        println!("{} tiles, {} ns", boxes.len(), samples[7]);
    }
}
