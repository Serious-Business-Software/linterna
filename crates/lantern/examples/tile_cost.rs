//! CPU cost of building a maze draw list, with buffers reused between frames.
use game::{DrawList, Game};
use lantern::{Lantern, LanternConfig, draw::draw};
use std::{hint::black_box, time::Instant};

fn main() {
    let output = std::env::args().any(|a| a == "--output");
    for side in [16, 64] {
        for mode in ["new", "partial", "full"] {
            let mut s = Lantern::init(
                &LanternConfig {
                    width: side,
                    height: side,
                    ..Default::default()
                },
                42,
            )
            .unwrap();
            if mode != "new" {
                for (i, seen) in s.seen.iter_mut().enumerate() {
                    *seen = mode == "full" || i % 3 == 0;
                }
            }
            let mut list = DrawList::default();
            draw(&s, &mut list);
            if output {
                println!("{list:?}");
                continue;
            }
            let mut times = Vec::new();
            let n = if side == 16 { 200 } else { 12 };
            for _ in 0..11 {
                let start = Instant::now();
                for _ in 0..n {
                    list.clear();
                    draw(black_box(&s), &mut list);
                    black_box(&list);
                }
                times.push(start.elapsed().as_nanos() / n);
            }
            times.sort_unstable();
            println!("{side}x{side} {mode},{}", times[5]);
        }
    }
}

#[test]
fn lighting_matches_full_distances_during_moves() {
    for seed in 0..4 {
        let mut s = Lantern::init(&LanternConfig::default(), seed).unwrap();
        for cell in 0..s.maze.cells() {
            s.player.at = cell;
            for next in [None, s.maze.exits(cell).next()] {
                s.player.next = next;
                let source = s.player.cells().collect::<Vec<_>>();
                let distances = s.maze.distances(&source);
                for radius in [0, 1, 3, 10, 1000, u32::MAX] {
                    s.params.light = radius;
                    let expected = distances.iter().map(|&d| d <= radius).collect::<Vec<_>>();
                    assert_eq!(lantern::rules::lit(&s), expected);
                }
            }
        }
    }
}
