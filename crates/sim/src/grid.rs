//! The spatial grid: bin every slot into a cell, sort the keys, and record each cell's range.

use crate::scenario::Resolved;
use crate::world::World;
use fixed::{CHUNK_SHIFT, Fx, Vec2Fx, WorldPos};
use rayon::prelude::*;
use std::ops::Range;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};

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

impl Grid {
    /// Coalesced sorted ranges for the rows of the clipped 3x3 neighborhood.
    pub(crate) fn adjacent_ranges(&self, cell: u32) -> impl Iterator<Item = Range<usize>> + '_ {
        let (x, y) = (cell % self.width, cell / self.width);
        let left = x.saturating_sub(1);
        let right = (x + 1).min(self.width - 1);
        (y.saturating_sub(1)..=(y + 1).min(self.height - 1)).filter_map(move |row| {
            let base = row * self.width;
            let first = (base + left) as usize;
            let ends = &self.cell_end[first..=(base + right) as usize];
            // Occupied cells in the same row are consecutive in the sorted arrays.
            let start = self.cell_start[first + ends.iter().position(|&end| end != 0)?];
            let end = ends.iter().copied().rfind(|&end| end != 0)?;
            Some(start as usize..end as usize)
        })
    }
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

const SLOT_CHUNK: usize = 16_384;
const DEAD_CELL: u32 = u32::MAX;

/// Reusable storage for the stable grid build and the cell-ordered steering inputs.
#[derive(Default)]
pub struct CountingGrid {
    pub(crate) grid: Grid,
    pub(crate) positions: Vec<WorldPos>,
    pub(crate) velocities: Vec<Vec2Fx>,
    pub(crate) rank: Vec<AtomicU32>,
    cells: Vec<u32>,
    offsets: Vec<u32>,
    row_starts: Vec<usize>,
    row_keys: Vec<AtomicU64>,
}

impl CountingGrid {
    /// Rebuilds the grid and gathers live motion in key order. Both modes produce the same grid.
    pub fn build(&mut self, w: &World, par: bool) -> &Grid {
        let h = &w.horde;
        let n = h.state.len();
        let grid = &mut self.grid;
        grid.width = w.params.arena.size_chunks[0] << CELLS_PER_CHUNK_SHIFT;
        grid.height = w.params.arena.size_chunks[1] << CELLS_PER_CHUNK_SHIFT;
        let (width, height) = (grid.width as usize, grid.height as usize);
        self.cells.resize(n, 0);
        grid.keys.resize(n, 0);
        grid.cell_start.resize(width * height, 0);
        grid.cell_end.resize(width * height, 0);
        self.rank.resize_with(n, AtomicU32::default);
        if !par {
            // A single writer can scatter directly into cells. Slot order
            // breaks ties and dead slots follow the live prefix in ID order.
            // A bit per 64 cells keeps the occupancy scan compact even
            // for sparse arenas. Reuse the parallel offsets buffer.
            const BLOCK: usize = 64;
            const BITS: usize = u32::BITS as usize;
            grid.cell_start.fill(0);
            grid.cell_end.fill(0);
            self.offsets
                .resize(grid.cell_end.len().div_ceil(BLOCK * BITS), 0);
            self.offsets.fill(0);
            for (i, cell) in self.cells.iter_mut().enumerate() {
                *cell = if h.alive(i) {
                    let c = cell_of(&w.params, h.pos(i));
                    let block = c as usize / BLOCK;
                    self.offsets[block / BITS] |= 1 << (block % BITS);
                    grid.cell_end[c as usize] += 1;
                    c
                } else {
                    DEAD_CELL
                };
            }
            let mut live = 0;
            for (word, &mask) in self.offsets.iter().enumerate() {
                let mut occupied = mask;
                while occupied != 0 {
                    // Consume low bits first to preserve ascending cell order.
                    let first = (word * BITS + occupied.trailing_zeros() as usize) * BLOCK;
                    occupied &= occupied - 1;
                    let last = (first + BLOCK).min(grid.cell_end.len());
                    let starts = &mut grid.cell_start[first..last];
                    let ends = &mut grid.cell_end[first..last];
                    for (start, end) in starts.iter_mut().zip(ends) {
                        let count = *end;
                        *start = if count == 0 { 0 } else { live };
                        *end = *start;
                        live += count;
                    }
                }
            }
            self.positions.resize(live as usize, WorldPos::default());
            self.velocities.resize(live as usize, Vec2Fx::ZERO);
            for (i, &cell) in self.cells.iter().enumerate() {
                let key = u64::from(cell) << 32 | i as u64;
                if cell == DEAD_CELL {
                    grid.keys[live as usize] = key;
                    live += 1;
                    continue;
                }
                let cursor = &mut grid.cell_end[cell as usize];
                let k = *cursor as usize;
                grid.keys[k] = key;
                self.positions[k] = h.pos(i);
                self.velocities[k] = Vec2Fx::new(Fx(h.vel_x[i]), Fx(h.vel_y[i]));
                *self.rank[i].get_mut() = *cursor;
                *cursor += 1;
            }
            return grid;
        }
        let buckets = height + 1;
        let bucket = |cell| {
            if cell == DEAD_CELL {
                height
            } else {
                cell as usize / width
            }
        };
        self.offsets.resize(n.div_ceil(SLOT_CHUNK) * buckets, 0);
        let count = |chunk: usize, cells: &mut [u32], counts: &mut [u32]| {
            counts.fill(0);
            for (offset, cell) in cells.iter_mut().enumerate() {
                let i = chunk * SLOT_CHUNK + offset;
                *cell = if h.alive(i) {
                    cell_of(&w.params, h.pos(i))
                } else {
                    DEAD_CELL
                };
                counts[bucket(*cell)] += 1;
            }
        };
        self.cells
            .par_chunks_mut(SLOT_CHUNK)
            .zip(self.offsets.par_chunks_mut(buckets))
            .enumerate()
            .for_each(|(chunk, (cells, counts))| count(chunk, cells, counts));

        // Prefix in row, then chunk order. Each chunk owns a disjoint part of every row.
        self.row_starts.resize(buckets, 0);
        let mut cursor = 0;
        for (row, start) in self.row_starts.iter_mut().enumerate() {
            *start = cursor as usize;
            for offset in self.offsets.iter_mut().skip(row).step_by(buckets) {
                let count = *offset;
                *offset = cursor;
                cursor += count;
            }
        }

        self.row_keys.resize_with(n, AtomicU64::default);
        let row_keys = &self.row_keys;
        let scatter = |chunk: usize, cells: &[u32], offsets: &mut [u32]| {
            for (offset, &cell) in cells.iter().enumerate() {
                let dest = &mut offsets[bucket(cell)];
                let id = chunk * SLOT_CHUNK + offset;
                // Disjoint destinations, with all stores joined before the column pass.
                row_keys[*dest as usize].store(u64::from(cell) << 32 | id as u64, Relaxed);
                *dest += 1;
            }
        };
        self.cells
            .par_chunks(SLOT_CHUNK)
            .zip(self.offsets.par_chunks_mut(buckets))
            .enumerate()
            .for_each(|(chunk, (cells, offsets))| scatter(chunk, cells, offsets));

        let live = self.row_starts[height];
        self.positions.resize(live, WorldPos::default());
        self.velocities.resize(live, Vec2Fx::ZERO);
        let rank = &self.rank;
        let (keys, dead) = grid.keys.split_at_mut(live);
        let starts = &self.row_starts;
        let rows = split_rows(keys, starts)
            .zip(split_rows(&mut self.positions, starts))
            .zip(split_rows(&mut self.velocities, starts))
            .zip(grid.cell_start.chunks_mut(width))
            .zip(grid.cell_end.chunks_mut(width))
            .enumerate()
            .map(|(y, ((((keys, positions), velocities), start), end))| {
                let base = starts[y];
                let input = &row_keys[base..starts[y + 1]];
                move || {
                    end.fill(0);
                    if input.is_empty() {
                        start.fill(0);
                        return;
                    }
                    let first_cell = y * width;
                    let column = |key: u64| (key >> 32) as usize - first_cell;
                    for key in input {
                        end[column(key.load(Relaxed))] += 1;
                    }
                    // Use the range arrays as column counts and cursors during the scatter.
                    let mut cursor = 0;
                    for (start, &count) in start.iter_mut().zip(end.iter()) {
                        *start = cursor;
                        cursor += count;
                    }
                    for key in input {
                        let key = key.load(Relaxed);
                        let cursor = &mut start[column(key)];
                        let k = *cursor as usize;
                        let i = key as u32 as usize;
                        keys[k] = key;
                        positions[k] = h.pos(i);
                        velocities[k] = Vec2Fx::new(Fx(h.vel_x[i]), Fx(h.vel_y[i]));
                        rank[i].store((base + k) as u32, Relaxed);
                        *cursor += 1;
                    }
                    for (start, end) in start.iter_mut().zip(end) {
                        if *end == 0 {
                            *start = 0;
                        } else {
                            let upper = base as u32 + *start;
                            *start = upper - *end;
                            *end = upper;
                        }
                    }
                }
            });
        rows.collect::<Vec<_>>()
            .into_par_iter()
            .for_each(|row| row());
        dead.iter_mut()
            .zip(&row_keys[live..])
            .for_each(|(key, source)| *key = source.load(Relaxed));
        grid
    }
}

fn split_rows<'a, T>(
    mut slots: &'a mut [T],
    starts: &'a [usize],
) -> impl Iterator<Item = &'a mut [T]> {
    starts.windows(2).map(move |bounds| {
        let (row, rest) = std::mem::take(&mut slots).split_at_mut(bounds[1] - bounds[0]);
        slots = rest;
        row
    })
}
