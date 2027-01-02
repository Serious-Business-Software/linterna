//! What Lantern draws: only lit and remembered tiles, walls included (the darkness is everything else), the exit once it has been
//! seen, wanderers only while lit, the player, and a brief ring where a noise was made.
//!
//! With `art` on, the same items are sprites from `assets.json`: floor and wall tiles (remembered ones tinted
//! gray), the exit above them, then wanderers, then the player, who faces and animates its move.
//!
//! The maze is drawn as a (2w+1) by (2h+1) grid of one-unit tiles: cells at odd coordinates, the sides between them
//! (a wall or an opening) at mixed ones, and corners, always wall, at even ones. Tile (0, 0) is the top-left corner.

use crate::maze::{EAST, SOUTH};
use crate::rules::{LanternState, Mover, Phase, RING_TICKS, TICK_RATE, lit, nearest_cell};
use crate::sprites::{EXIT, FLOOR, PLAYER, WALL, WANDERER};
use fixed::{Fx, Vec2Fx, WorldPos};
use game::text::{Align, FontId};
use game::{Color, DrawItem, DrawList, SCREEN_SIZE, Space, SpriteId};

pub const PLAYER_ID: u32 = 1;
pub const EXIT_ID: u32 = 2;
/// Wanderer `i` has id `WANDERER_ID + i`.
pub const WANDERER_ID: u32 = 10;
/// The ring's dots have ids from `RING_ID`.
pub const RING_ID: u32 = 5000;
/// The end message's dark band and its text, both on the virtual screen.
pub const MESSAGE_BAND_ID: u32 = 3;
pub const MESSAGE_ID: u32 = 4;
/// Tile `ty * (2w + 1) + tx` has id `TILE_ID` plus that index.
pub const TILE_ID: u32 = 10_000;
const ONE: i32 = 1 << 16;
/// cos(30 k degrees) in Q16.16 for k in 0..12; sin is the same table three places on.
const COS30: [i32; 12] = [
    ONE, 56756, 32768, 0, -32768, -56756, -ONE, -56756, -32768, 0, 32768, 56756,
];

/// The world position of a point `x`, `y` raw units from the maze centre (y up).
fn at(x: i32, y: i32) -> WorldPos {
    WorldPos {
        chunk: [0, 0],
        local: [Fx(Fx::from_int(512).0 + x), Fx(Fx::from_int(512).0 + y)],
    }
}

/// The offset of tile (tx, ty) from the maze centre, raw units.
fn tile_offset(s: &LanternState, tx: i32, ty: i32) -> (i32, i32) {
    let (w, h) = (s.maze.width as i32, s.maze.height as i32);
    ((tx - w) * ONE, (h - ty) * ONE)
}

fn cell_offset(s: &LanternState, c: usize) -> (i32, i32) {
    let w = s.maze.width as usize;
    tile_offset(s, (c % w * 2 + 1) as i32, (c / w * 2 + 1) as i32)
}

/// Where a mover is drawn: part of the way along its current move.
fn mover_pos(s: &LanternState, m: &Mover) -> WorldPos {
    let (x, y) = cell_offset(s, m.at);
    let Some(next) = m.next else { return at(x, y) };
    let (nx, ny) = cell_offset(s, next);
    let done = i64::from(m.dur - m.left);
    let part = |a: i32, b: i32| a + ((i64::from(b - a) * done) / i64::from(m.dur.max(1))) as i32;
    at(part(x, nx), part(y, ny))
}

/// Whether tile (tx, ty) is floor: a cell, or a side between two cells that is open.
fn floor(s: &LanternState, tx: usize, ty: usize) -> bool {
    let w = s.maze.width as usize;
    let cell = |x: usize, y: usize| y / 2 * w + x / 2;
    match (tx % 2, ty % 2) {
        (1, 1) => true,
        (0, 1) => tx > 0 && tx < 2 * w && s.maze.open[cell(tx - 1, ty)] & EAST != 0,
        (1, 0) => {
            ty > 0 && ty < 2 * s.maze.height as usize && s.maze.open[cell(tx, ty - 1)] & SOUTH != 0
        }
        _ => false,
    }
}

/// A sprite drawn in place of a shape: `sprite` filling `half`, facing left when `west`.
fn art(center: WorldPos, half: Vec2Fx, sprite: SpriteId, frame: u16, west: bool) -> DrawItem {
    let layer = [(EXIT, 1), (WANDERER, 2), (PLAYER, 3)];
    DrawItem::Sprite {
        center,
        half,
        sprite,
        frame,
        flip_x: west,
        tint: Color::White,
        layer: layer.iter().find(|l| l.0 == sprite).map_or(0, |l| l.1),
    }
}

/// A mover's sprite: a two-frame step cycle of `period` ticks per frame while it moves, facing its move.
fn mover_art(s: &LanternState, m: &Mover, sprite: SpriteId, period: u32) -> DrawItem {
    let frame = if m.next.is_some() {
        s.ticks / period % 2
    } else {
        0
    };
    let west = m.next.is_some_and(|n| n + 1 == m.at);
    let half = Vec2Fx::new(Fx(ONE / 2), Fx(ONE / 2));
    art(mover_pos(s, m), half, sprite, frame as u16, west)
}

// Cell tiles have odd x. An even x touches the cells on either side.
// For a wall or corner, light (2) takes priority over memory (1).
fn visibility_row(row: &mut [u8], light: &[bool], seen: &[bool], w: usize, ty: usize) {
    let above = ty.saturating_sub(1) / 2 * w;
    let below = (ty / 2 * w).min(light.len() - w);
    let mut previous = 0;
    for (x, pair) in row.chunks_exact_mut(2).enumerate() {
        let current = if light[above + x] || light[below + x] {
            2
        } else {
            u8::from(seen[above + x] || seen[below + x])
        };
        pair[0] = previous.max(current);
        pair[1] = current;
        previous = current;
    }
    row[2 * w] = previous;
}

pub fn draw(s: &LanternState, out: &mut DrawList) {
    let light = lit(s);
    let (w, h) = (s.maze.width as usize, s.maze.height as usize);
    let (tw, th) = (2 * w + 1, 2 * h + 1);
    let half = Vec2Fx::new(Fx(ONE / 2), Fx(ONE / 2));
    let wall = Vec2Fx::new(Fx(ONE * 3 / 10), Fx(ONE * 3 / 10));
    let mut scratch = [0; 2 * crate::MAX_SIDE as usize + 1];
    // All validated configurations fit. Keep supporting larger custom mazes.
    let mut large;
    let row = if let Some(row) = scratch.get_mut(..tw) {
        row
    } else {
        large = vec![0; tw];
        &mut large[..]
    };
    for ty in 0..th {
        visibility_row(row, &light, &s.seen, w, ty);
        for (tx, &visibility) in row.iter().enumerate() {
            if visibility == 0 {
                continue;
            }
            let floor = floor(s, tx, ty);
            let (color, half) = match (floor, visibility) {
                (true, 2) => (Color::Gray, half),
                (false, 2) => (Color::Orange, half),
                // Remembered walls are smaller so the outline stays readable.
                _ => (Color::Dim, if floor { half } else { wall }),
            };
            let (x, y) = tile_offset(s, tx as i32, ty as i32);
            let rect = if s.params.art {
                let sprite = if floor { FLOOR } else { WALL };
                let mut tile = art(at(x, y), half, sprite, 0, false);
                if let (DrawItem::Sprite { tint, .. }, Color::Dim) = (&mut tile, color) {
                    *tint = Color::Gray;
                }
                tile
            } else {
                DrawItem::Rect {
                    center: at(x, y),
                    half,
                    color,
                }
            };
            out.push(TILE_ID + (ty * tw + tx) as u32, false, rect);
        }
    }
    if light[s.exit] || s.seen[s.exit] {
        let (x, y) = cell_offset(s, s.exit);
        let exit = if s.params.art {
            art(at(x, y), half, EXIT, 0, false)
        } else {
            DrawItem::Rect {
                center: at(x, y),
                half,
                color: Color::Green,
            }
        };
        out.push(EXIT_ID, false, exit);
    }
    if let Some((cell, age)) = s.ring {
        let (x, y) = cell_offset(s, cell);
        let r = Fx(ONE / 2 + (5 * ONE / 2) * age as i32 / RING_TICKS as i32);
        for k in 0..12 {
            let (dx, dy) = (r.mul(Fx(COS30[k])).0, r.mul(Fx(COS30[(k + 9) % 12])).0);
            let dot = DrawItem::Circle {
                center: at(x + dx, y + dy),
                radius: Fx(ONE / 8),
                color: Color::Cyan,
            };
            out.push(RING_ID + k as u32, false, dot);
        }
    }
    for (i, wanderer) in s.wanderers.iter().enumerate() {
        if light[nearest_cell(&wanderer.mover)] && s.params.art {
            let body = mover_art(s, &wanderer.mover, WANDERER, 8);
            out.push(WANDERER_ID + i as u32, false, body);
        } else if light[nearest_cell(&wanderer.mover)] {
            let body = DrawItem::Circle {
                center: mover_pos(s, &wanderer.mover),
                radius: Fx(ONE * 2 / 5),
                color: Color::Red,
            };
            out.push(WANDERER_ID + i as u32, false, body);
        }
    }
    let body = if s.params.art {
        mover_art(s, &s.player, PLAYER, 4)
    } else {
        DrawItem::Circle {
            center: mover_pos(s, &s.player),
            radius: Fx(ONE * 2 / 5),
            color: Color::Yellow,
        }
    };
    out.push(PLAYER_ID, false, body);
    if let Some(text) = end_message(s) {
        message(text, out);
    }
}

/// What the game says once a run is over: caught, or escaped with the time in seconds to one decimal (rounded half
/// up, in integer tenths so it is exact).
pub fn end_message(s: &LanternState) -> Option<String> {
    match s.phase {
        Phase::Playing => None,
        Phase::Caught { .. } => {
            Some("A wanderer caught you. Press Space to try again.".to_string())
        }
        Phase::Escaped => {
            let rate = u64::from(TICK_RATE);
            let tenths = (u64::from(s.ticks) * 10 + rate / 2) / rate;
            let secs = format!("{}.{}", tenths / 10, tenths % 10);
            Some(format!(
                "You escaped in {secs} seconds. Press Space to play again."
            ))
        }
    }
}

/// `text` centred on the virtual screen at 24 px, over a black band as wide as the screen.
fn message(text: String, out: &mut DrawList) {
    let [w, h] = SCREEN_SIZE;
    let line = FontId::DEFAULT
        .font()
        .size(24)
        .map_or(Fx::from_int(30), |f| f.line_height);
    let band = DrawItem::Rect {
        center: WorldPos::from_units(Fx::from_int(w / 2), Fx::from_int(h / 2)),
        half: Vec2Fx::new(Fx::from_int(w / 2), line),
        color: Color::Black,
    };
    out.push_in(Space::Screen, MESSAGE_BAND_ID, false, band);
    let top = Fx::from_int(h / 2).sub(line.div(Fx::from_int(2)));
    let item = DrawItem::Text {
        pos: WorldPos::from_units(Fx::from_int(w / 2), top),
        text,
        font: FontId::DEFAULT,
        px: 24,
        color: Color::White,
        align: Align::Center,
        max_width: None,
        layer: 0,
    };
    out.push_in(Space::Screen, MESSAGE_ID, false, item);
}

#[test]
fn row_visibility_matches_neighbor_scans() {
    for (w, h) in [(2, 3), (7, 5), (64, 64)] {
        let light: Vec<_> = (0..w * h).map(|i| i % 7 == 0).collect();
        let seen: Vec<_> = (0..w * h).map(|i| i % 3 == 1).collect();
        let mut row = vec![0; 2 * w + 1];
        for ty in 0..=2 * h {
            visibility_row(&mut row, &light, &seen, w, ty);
            for (tx, &got) in row.iter().enumerate() {
                let touches = |cells: &[bool]| {
                    (ty.saturating_sub(1) / 2..=(ty / 2).min(h - 1)).any(|y| {
                        (tx.saturating_sub(1) / 2..=(tx / 2).min(w - 1)).any(|x| cells[y * w + x])
                    })
                };
                assert_eq!(
                    got,
                    if touches(&light) {
                        2
                    } else {
                        u8::from(touches(&seen))
                    }
                );
            }
        }
    }
}
