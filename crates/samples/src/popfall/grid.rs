//! The hex grid of balls: offset rows hanging from the ceiling, neighbours, clusters and level generation.

use linterna::prelude::*;
use serde::Serialize;

/// Cells in an even row; odd rows sit half a ball to the right and hold one fewer.
pub const COLS: usize = 8;
/// Rows the grid can hold, counted down from the ceiling.
pub const ROWS: usize = 14;
/// The most colours a level can use; colours are `1..=MAX_COLORS` and `0` is an empty cell.
pub const MAX_COLORS: u8 = 7;

/// How hard level `n` is: colours in play, rows hung at the start, and shots between ceiling drops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LevelParams {
    pub colors: u8,
    pub rows: usize,
    pub press_every: u32,
}

impl LevelParams {
    /// Level 1 has 3 colours and 4 rows with a drop every 8 shots; every two levels add a colour and a row
    /// and take a shot off the interval, up to 7 colours, 9 rows and a drop every 4 shots.
    pub fn for_level(level: u32) -> LevelParams {
        let step = level.max(1) - 1;
        LevelParams {
            colors: (3 + step / 2).min(u32::from(MAX_COLORS)) as u8,
            rows: (4 + step as usize / 2).min(9),
            press_every: 8u32.saturating_sub(step / 2).max(4),
        }
    }
}

/// The balls, row by row from the ceiling. Each cell is `0` (empty) or a colour `1..=MAX_COLORS`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Grid {
    pub cells: Vec<u8>,
}

/// Cells in `row`.
pub fn width(row: usize) -> usize {
    COLS - row % 2
}

/// The neighbours of a cell that lie inside the grid.
pub fn neighbors(row: usize, col: usize) -> Vec<(usize, usize)> {
    let (r, c) = (row as i32, col as i32);
    // An even row's upper and lower neighbours are at `c - 1` and `c`; an odd row's at `c` and `c + 1`.
    let shift = r % 2;
    let around = [
        (r, c - 1),
        (r, c + 1),
        (r - 1, c - 1 + shift),
        (r - 1, c + shift),
        (r + 1, c - 1 + shift),
        (r + 1, c + shift),
    ];
    around
        .into_iter()
        .filter(|&(r, c)| {
            r >= 0 && (r as usize) < ROWS && c >= 0 && (c as usize) < width(r as usize)
        })
        .map(|(r, c)| (r as usize, c as usize))
        .collect()
}

impl Grid {
    pub fn empty() -> Grid {
        Grid {
            cells: vec![0; ROWS * COLS],
        }
    }

    /// A grid from text rows: `.` is empty and `1` to `7` a colour. `None` for a bad character or too many rows.
    pub fn from_rows<S: AsRef<str>>(rows: &[S]) -> Option<Grid> {
        let mut grid = Grid::empty();
        if rows.len() > ROWS {
            return None;
        }
        for (row, text) in rows.iter().enumerate() {
            for (col, ch) in text.as_ref().chars().enumerate() {
                let color = match ch {
                    '.' => 0,
                    '1'..='7' => ch as u8 - b'0',
                    _ => return None,
                };
                if col >= width(row) {
                    if color != 0 {
                        return None;
                    }
                    continue;
                }
                grid.set(row, col, color);
            }
        }
        Some(grid)
    }

    pub fn get(&self, row: usize, col: usize) -> u8 {
        self.cells[row * COLS + col]
    }

    pub fn set(&mut self, row: usize, col: usize, color: u8) {
        self.cells[row * COLS + col] = color;
    }

    /// Every cell position, row by row.
    pub fn positions() -> impl Iterator<Item = (usize, usize)> {
        (0..ROWS).flat_map(|r| (0..width(r)).map(move |c| (r, c)))
    }

    /// Occupied cells.
    pub fn count(&self) -> u32 {
        self.cells.iter().filter(|&&c| c != 0).count() as u32
    }

    /// The colours on the board, ascending.
    pub fn colors(&self) -> Vec<u8> {
        (1..=MAX_COLORS)
            .filter(|c| self.cells.contains(c))
            .collect()
    }

    /// The deepest occupied row, if any.
    pub fn lowest_row(&self) -> Option<usize> {
        Grid::positions()
            .filter(|&(r, c)| self.get(r, c) != 0)
            .map(|(r, _)| r)
            .max()
    }

    /// Cells reachable from `starts` through occupied neighbours that `keep` accepts.
    fn flood(&self, starts: &[(usize, usize)], keep: impl Fn(u8) -> bool) -> Vec<(usize, usize)> {
        let mut seen = [false; ROWS * COLS];
        let mut todo: Vec<(usize, usize)> = Vec::new();
        for &(r, c) in starts {
            if keep(self.get(r, c)) && !seen[r * COLS + c] {
                seen[r * COLS + c] = true;
                todo.push((r, c));
            }
        }
        let mut found = Vec::new();
        while let Some((r, c)) = todo.pop() {
            found.push((r, c));
            for (nr, nc) in neighbors(r, c) {
                if keep(self.get(nr, nc)) && !seen[nr * COLS + nc] {
                    seen[nr * COLS + nc] = true;
                    todo.push((nr, nc));
                }
            }
        }
        found
    }

    /// Pops the same-colour cluster through `(row, col)` when it holds at least three balls, then drops whatever
    /// no longer hangs from the ceiling. Returns how many popped and how many fell.
    pub fn settle(&mut self, row: usize, col: usize) -> (u32, u32) {
        let color = self.get(row, col);
        let cluster = self.flood(&[(row, col)], |c| c == color && c != 0);
        if cluster.len() < 3 {
            return (0, 0);
        }
        for &(r, c) in &cluster {
            self.set(r, c, 0);
        }
        (cluster.len() as u32, self.drop_floating())
    }

    /// Removes every ball no longer connected to the ceiling and returns how many fell.
    pub fn drop_floating(&mut self) -> u32 {
        let top: Vec<(usize, usize)> = (0..COLS).map(|c| (0, c)).collect();
        let mut held = [false; ROWS * COLS];
        for (r, c) in self.flood(&top, |color| color != 0) {
            held[r * COLS + c] = true;
        }
        let mut fell = 0;
        for (r, c) in Grid::positions() {
            if self.get(r, c) != 0 && !held[r * COLS + c] {
                self.set(r, c, 0);
                fell += 1;
            }
        }
        fell
    }
}

/// Which cells a pattern leaves empty. Patterns past level 2 open pockets that a straight shot cannot
/// reach well, so bank shots off the walls pay.
fn keep(pattern: u32, shift: u32, row: usize, col: usize, rows: usize) -> bool {
    // Twice the ball's x in units: even rows sit at 1, 3, 5..., odd rows at 2, 4, 6...
    let x2 = (2 * col + 1 + row % 2) as u32;
    match pattern {
        // Hanging columns with gaps between them.
        1 => row < 2 || !(x2 / 2 + shift).is_multiple_of(4),
        // A curtain: the lower half hangs only in the middle, leaving pockets by the walls.
        2 => row < rows.div_ceil(2) || (5..=11).contains(&x2),
        _ => true,
    }
}

/// Level `level` of the run seeded `seed`. It depends only on the two, drawing from `TickCtx::rand` with the
/// level as the counter, so the same run always meets the same boards.
pub fn generate(seed: u32, level: u32) -> Grid {
    let params = LevelParams::for_level(level);
    let ctx = TickCtx::new(seed, level);
    let pattern = if level < 3 { 0 } else { ctx.rand(1, 0) % 3 };
    let shift = ctx.rand(1, 1) % 4;
    let mut grid = Grid::empty();
    for (i, (r, c)) in Grid::positions().enumerate() {
        if r < params.rows && keep(pattern, shift, r, c, params.rows) {
            grid.set(
                r,
                c,
                1 + (ctx.rand(0, i as u32) % u32::from(params.colors)) as u8,
            );
        }
    }
    grid.drop_floating();
    grid
}
