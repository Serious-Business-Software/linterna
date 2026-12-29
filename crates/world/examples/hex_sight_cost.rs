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
use fixed::Fx;
use world::*;
fn main() {
    let grid = HexGrid::new(
        HexOrientation::PointyTop,
        HexOffset::Odd,
        Fx::from_int(28),
        Fx::from_int(32),
    );
    let map = TileMap::new(0, 1, |_, _| Chunk::filled(Tile::EMPTY));
    for blocked in [false, true] {
        for r in [16, 32, 48] {
            measure(&format!("hex{r}blocked{blocked}"), || {
                hex_visible(&map, grid, Hex::new(0, 0), r, &|_| black_box(blocked))
            });
        }
    }
}
