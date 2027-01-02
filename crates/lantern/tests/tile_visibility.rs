//! Every drawn tile, against a slow look at the cells it touches: one for a cell, two for a side, four for a corner.

use fixed::{Fx, Vec2Fx};
use game::{Color, DrawItem, DrawList, Game};
use lantern::draw::TILE_ID;
use lantern::maze::{EAST, Maze, SOUTH};
use lantern::rules::{Mover, lit};
use lantern::sprites::{FLOOR, WALL};
use lantern::{Lantern, LanternConfig, LanternState};

const SIZES: [(u32, u32); 9] = [
    (2, 2),
    (2, 7),
    (7, 2),
    (6, 5),
    (15, 11),
    (64, 3),
    (64, 64),
    // No config allows these, but a maze can be made so.
    (1, 4),
    (90, 3),
];

fn state(w: u32, h: u32, seed: u32, art: bool) -> LanternState {
    let config = LanternConfig {
        wanderers: 0,
        art,
        ..LanternConfig::default()
    };
    let mut s = Lantern::init(&config, seed).unwrap();
    s.maze = Maze::generate(w, h, 2, seed);
    (s.params.width, s.params.height) = (w, h);
    s.exit = s.maze.cells() - 1;
    s.seen = vec![false; s.maze.cells()];
    s
}

/// The tiles in drawing order: id, offset from the middle, half size, colour and whether it is floor.
fn slow_tiles(s: &LanternState) -> Vec<(u32, [i32; 2], Fx, Color, bool)> {
    let light = lit(s);
    let (w, h) = (s.maze.width as i32, s.maze.height as i32);
    let mut out = Vec::new();
    for ty in 0..=2 * h {
        for tx in 0..=2 * w {
            // Cell (x, y) is tile (2x + 1, 2y + 1), and a tile touches the cells at most one tile away.
            let near = |t: i32, n| {
                (t / 2 - 1..=t / 2)
                    .filter(move |c| (0..n).contains(c) && (2 * c + 1 - t).abs() <= 1)
            };
            let touched: Vec<usize> = near(ty, h)
                .flat_map(|y| near(tx, w).map(move |x| (y * w + x) as usize))
                .collect();
            let open = |side| touched.len() == 2 && s.maze.open[touched[0]] & side != 0;
            let floor = match (tx % 2, ty % 2) {
                (1, 1) => true,
                (0, 1) => open(EAST),
                (1, 0) => open(SOUTH),
                _ => false,
            };
            let lit = touched.iter().any(|&c| light[c]);
            let seen = touched.iter().any(|&c| s.seen[c]);
            let (color, half) = match (lit, seen, floor) {
                (true, _, true) => (Color::Gray, Fx::ratio(1, 2)),
                (true, _, false) => (Color::Orange, Fx::ratio(1, 2)),
                (false, true, true) => (Color::Dim, Fx::ratio(1, 2)),
                (false, true, false) => (Color::Dim, Fx((1 << 16) * 3 / 10)),
                (false, false, _) => continue,
            };
            let id = TILE_ID + (ty * (2 * w + 1) + tx) as u32;
            out.push((id, [tx - w, h - ty], half, color, floor));
        }
    }
    out
}

fn check(s: &LanternState, name: &str) -> usize {
    let mut list = DrawList::default();
    Lantern::draw(s, &mut list);
    let tiles: Vec<_> = list
        .items()
        .iter()
        .filter(|(id, _, _)| *id >= TILE_ID)
        .collect();
    let want = slow_tiles(s);
    assert_eq!(tiles.len(), want.len(), "{name}");
    for (found, (id, [x, y], half, color, floor)) in tiles.into_iter().zip(want) {
        let half = Vec2Fx::new(half, half);
        let center = fixed::WorldPos {
            chunk: [0, 0],
            local: [Fx::from_int(512 + x), Fx::from_int(512 + y)],
        };
        let item = if s.params.art {
            DrawItem::Sprite {
                center,
                half,
                sprite: if floor { FLOOR } else { WALL },
                frame: 0,
                flip_x: false,
                tint: if color == Color::Dim {
                    Color::Gray
                } else {
                    Color::White
                },
                layer: 0,
            }
        } else {
            DrawItem::Rect {
                center,
                half,
                color,
            }
        };
        assert_eq!(*found, (id, false, item), "{name}");
    }
    // Everything else comes after the tiles.
    let first_other = list.items().iter().position(|(id, _, _)| *id < TILE_ID);
    assert_eq!(first_other, Some(list.items().len() - 1 - others(s)));
    first_other.unwrap()
}

/// How many items beside the player follow the tiles: the exit, once it is seen.
fn others(s: &LanternState) -> usize {
    usize::from(lit(s)[s.exit] || s.seen[s.exit])
}

#[test]
fn tiles_match_a_look_at_every_cell_they_touch() {
    let mut drawn = 0;
    for (w, h) in SIZES {
        for seed in 0..10 {
            let mut s = state(w, h, seed, seed % 2 == 0);
            let cells = s.maze.cells() as u32;
            let pick = |n, below| fixed::rand_below(fixed::rand(seed, n, w, 8), below);
            // Few cells remembered, or most of them, and light from nothing but one cell to several.
            let share = [1, 4, 9][seed as usize % 3];
            s.seen = (0..cells).map(|c| pick(c, 10) < share).collect();
            s.params.light = seed % 4;
            // At both ends of the map, then anywhere.
            let at = [0, cells - 1, w - 1, pick(9999, cells)][seed as usize % 4] as usize;
            s.player = Mover::new(at);
            drawn += check(&s, &format!("{w} by {h}, seed {seed}"));
        }
    }
    assert!(drawn > 10_000, "{drawn}");
}

#[test]
fn one_remembered_cell_shows_its_nine_tiles_wherever_it_is() {
    for (w, h) in [(2, 2), (5, 4)] {
        for cell in 0..(w * h) as usize {
            let mut s = state(w, h, 2, false);
            s.params.light = 0;
            s.player = Mover::new(0);
            s.seen[cell] = true;
            let tiles = check(&s, &format!("{w} by {h}, cell {cell}"));
            assert!((9..=18).contains(&tiles), "{tiles}");
        }
    }
}
