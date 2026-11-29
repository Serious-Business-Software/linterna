//! The spatial grid: bin every slot into a cell, sort the keys, and record each cell's range.

use crate::scenario::Resolved;
use crate::world::World;
use fixed::{CHUNK_SHIFT, WorldPos};
use rayon::prelude::*;

/// A cell is `1 << 17` raw units, which is 2 world units.
pub const CELL_SHIFT: u32 = 17;
const CELLS_PER_CHUNK_SHIFT: u32 = CHUNK_SHIFT - CELL_SHIFT;

/// Sorted slot keys plus a dense half-open range per cell. Keep one and rebuild it every tick.
#[derive(Clone, Debug, Default)]
pub struct Grid {
    pub width: u32,
    pub height: u32,
    pub keys: Vec<u64>,
    pub cell_start: Vec<u32>,
    pub cell_end: Vec<u32>,
}

/// Arena-relative cell of `p` (`y * width + x`), clamped to the grid.
pub fn cell_of(r: &Resolved, p: WorldPos) -> u32 {
    let axis = |i: usize| {
        let rel = (i64::from(p.chunk[i]) - i64::from(r.arena.origin_chunk[i])) << CHUNK_SHIFT
            | i64::from(p.local[i].0);
        let n = i64::from(r.arena.size_chunks[i]) << CELLS_PER_CHUNK_SHIFT;
        ((rel >> CELL_SHIFT).clamp(0, n - 1)) as u32
    };
    axis(1) * (r.arena.size_chunks[0] << CELLS_PER_CHUNK_SHIFT) + axis(0)
}

/// Rebuilds `grid` from the current positions. Dead slots sort after every cell.
pub fn build_grid(w: &World, grid: &mut Grid) {
    build_grid_with(w, grid, false);
}

/// `build_grid`, with the keys built and sorted in parallel when `par` is set (same result).
pub fn build_grid_with(w: &World, grid: &mut Grid, par: bool) {
    let r = &w.params;
    grid.width = r.arena.size_chunks[0] << CELLS_PER_CHUNK_SHIFT;
    grid.height = r.arena.size_chunks[1] << CELLS_PER_CHUNK_SHIFT;
    let cells = grid.width as usize * grid.height as usize;
    grid.cell_start.resize(cells, 0);
    grid.cell_start.fill(0);
    grid.cell_end.resize(cells, 0);
    grid.cell_end.fill(0);
    grid.keys.clear();
    let key = |i: usize| {
        let cell = if w.horde.alive(i) {
            cell_of(r, w.horde.pos(i))
        } else {
            u32::MAX
        };
        (u64::from(cell) << 32) | i as u64
    };
    let n = w.horde.state.len();
    if par {
        grid.keys.par_extend((0..n).into_par_iter().map(key));
        grid.keys.par_sort_unstable();
    } else {
        grid.keys.extend((0..n).map(key));
        grid.keys.sort_unstable();
    }
    let mut prev = u32::MAX;
    for (k, key) in grid.keys.iter().enumerate() {
        let cell = (key >> 32) as u32;
        if cell == u32::MAX {
            break;
        }
        if cell != prev {
            grid.cell_start[cell as usize] = k as u32;
            prev = cell;
        }
        grid.cell_end[cell as usize] = k as u32 + 1;
    }
}
