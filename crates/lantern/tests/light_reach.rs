//! The cells the lantern lights, against distances found here by going over the whole maze until nothing changes.

use game::{Game, Inputs, TickCtx};
use lantern::maze::{Maze, SIDES};
use lantern::rules::{Mover, lit};
use lantern::{Lantern, LanternConfig, LanternState};

const RADII: [u32; 8] = [0, 1, 2, 3, 7, 1000, u32::MAX - 1, u32::MAX];

fn fresh(width: u32, height: u32, loops: u32, seed: u32) -> LanternState {
    let config = LanternConfig {
        width,
        height,
        loops,
        wanderers: 0,
        ..LanternConfig::default()
    };
    Lantern::init(&config, seed).unwrap()
}

fn slow_lit(s: &LanternState) -> Vec<bool> {
    let mut dist = vec![u32::MAX; s.maze.cells()];
    for c in s.player.cells() {
        dist[c] = 0;
    }
    loop {
        let mut changed = false;
        for c in 0..dist.len() {
            for side in SIDES {
                if let Some(n) = s.maze.step(c, side)
                    && dist[c] != u32::MAX
                    && dist[c] + 1 < dist[n]
                {
                    dist[n] = dist[c] + 1;
                    changed = true;
                }
            }
        }
        if !changed {
            return dist.iter().map(|&d| d <= s.params.light).collect();
        }
    }
}

fn check_everywhere(s: &mut LanternState, name: &str) {
    for at in 0..s.maze.cells() {
        // At rest, and on the way to each cell that is open, whose light starts from both ends.
        let next: Vec<_> = std::iter::once(None)
            .chain(s.maze.exits(at).map(Some))
            .collect();
        for next in next {
            s.player = Mover {
                at,
                next,
                left: 1,
                dur: 2,
            };
            for light in RADII {
                s.params.light = light;
                assert_eq!(lit(s), slow_lit(s), "{name}, {at} to {next:?}, {light}");
            }
        }
    }
}

#[test]
fn light_reaches_the_cells_near_enough_from_every_cell() {
    for (w, h, loops) in [(2, 2, 0), (2, 9, 1), (9, 2, 0), (7, 6, 0), (7, 6, 12)] {
        for seed in 0..4 {
            let mut s = fresh(w, h, loops, seed);
            check_everywhere(&mut s, &format!("{w} by {h}, seed {seed}"));
        }
    }
}

#[test]
fn light_does_not_pass_walls_without_a_way_round() {
    let mut s = fresh(6, 5, 0, 3);
    // Shut in every cell of the third column. Nothing may come through it, however far the light reaches.
    let (w, cells) = (6, s.maze.cells());
    for c in (0..cells).filter(|c| c % w == 2) {
        for side in SIDES {
            if let Some(n) = s.maze.neighbour(c, side) {
                let back = SIDES
                    .into_iter()
                    .find(|&b| s.maze.neighbour(n, b) == Some(c))
                    .unwrap();
                s.maze.open[n] &= !back;
            }
        }
        s.maze.open[c] = 0;
    }
    check_everywhere(&mut s, "a wall across");
    s.player = Mover::new(0);
    s.params.light = u32::MAX - 1;
    let light = lit(&s);
    assert!((0..cells).all(|c| !light[c] || c % w < 2));
    // The largest radius takes in even what cannot be reached.
    s.params.light = u32::MAX;
    assert!(lit(&s).iter().all(|&l| l));
}

#[test]
fn light_follows_sides_that_open_one_way_only() {
    let mut s = fresh(4, 3, 0, 1);
    for pattern in 0..200 {
        s.maze = Maze {
            width: 4,
            height: 3,
            open: (0..12)
                .map(|c| (fixed::rand(pattern, 0, c, 9) & 15) as u8)
                .collect(),
        };
        s.player = Mover::new(pattern as usize % 12);
        for light in RADII {
            s.params.light = light;
            assert_eq!(lit(&s), slow_lit(&s), "pattern {pattern}, {light}");
        }
    }
}

#[test]
fn a_run_remembers_exactly_what_was_lit() {
    for seed in 0..3 {
        let config = LanternConfig {
            bot: true,
            light: seed + 1,
            ..LanternConfig::default()
        };
        let mut s = Lantern::init(&config, seed).unwrap();
        let mut seen = slow_lit(&s);
        for tick in 0..300 {
            let mut ctx = TickCtx::new(seed, tick);
            Lantern::tick(&mut s, &Inputs::default(), &mut ctx);
            for (seen, lit) in seen.iter_mut().zip(slow_lit(&s)) {
                *seen |= lit;
            }
            assert_eq!(s.seen, seen, "seed {seed}, tick {tick}");
        }
        assert!(seen.iter().filter(|&&c| c).count() > 10);
    }
}
