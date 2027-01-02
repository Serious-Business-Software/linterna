//! Steering and integration: seek the player, separate from capped neighbors, then move.

use crate::grid::{CountingGrid, Grid, cell_of};
use crate::world::{Horde, World};
use fixed::{Fx, Vec2Fx, WorldPos};
use rayon::prelude::*;
use std::sync::atomic::Ordering::Relaxed;

/// Visits neighbors in the pinned order (3x3 cells, dy then dx, ascending sorted index), skipping
/// self and stopping at `cap`. Returns how many were visited.
fn scan<T>(
    grid: &Grid,
    cell: u32,
    cap: u32,
    items: &[T],
    is_self: impl Fn(usize, &T) -> bool,
    mut visit: impl FnMut(&T),
) -> u32 {
    let (cx, cy) = ((cell % grid.width) as i64, (cell / grid.width) as i64);
    let mut n = 0;
    for dy in -1..=1i64 {
        let y = cy + dy;
        if y < 0 || y >= i64::from(grid.height) {
            continue;
        }
        for dx in -1..=1i64 {
            let x = cx + dx;
            if x < 0 || x >= i64::from(grid.width) {
                continue;
            }
            let c = (y as usize) * grid.width as usize + x as usize;
            let start = grid.cell_start[c] as usize;
            let end = grid.cell_end[c] as usize;
            for (offset, item) in items[start..end].iter().enumerate() {
                if is_self(start + offset, item) {
                    continue;
                }
                if n == cap {
                    return n;
                }
                n += 1;
                visit(item);
            }
        }
    }
    n
}

/// How many neighbors slot `i` considers this tick (at most `max_neighbors`).
pub fn neighbors_considered(w: &World, grid: &Grid, i: usize) -> u32 {
    scan(
        grid,
        cell_of(&w.params, w.horde.pos(i)),
        w.params.enemy.max_neighbors,
        &grid.keys,
        |_, key| slot(*key) == i,
        |_| {},
    )
}

type Motion = (WorldPos, Vec2Fx);

fn slot(key: u64) -> usize {
    key as u32 as usize
}

fn velocity(h: &Horde, i: usize) -> Vec2Fx {
    Vec2Fx::new(Fx(h.vel_x[i]), Fx(h.vel_y[i]))
}

/// New position and velocity of alive slot `i`, read from the previous state only.
pub fn steer_one(w: &World, grid: &Grid, i: usize) -> (WorldPos, Vec2Fx) {
    let me = w.horde.pos(i);
    let mut push = Vec2Fx::ZERO;
    let radius_sq = separation_radius_sq(w);
    scan(
        grid,
        cell_of(&w.params, me),
        w.params.enemy.max_neighbors,
        &grid.keys,
        |_, key| slot(*key) == i,
        |key| push = separate(push, me, w.horde.pos(slot(*key)), radius_sq),
    );
    finish_motion(w, (me, velocity(&w.horde, i)), push)
}

fn separation_radius_sq(w: &World) -> u64 {
    let diameter = u64::from(w.params.enemy.radius.0.wrapping_mul(2) as u32);
    diameter * diameter
}

fn separate(push: Vec2Fx, me: WorldPos, neighbor: WorldPos, radius_sq: u64) -> Vec2Fx {
    let d = neighbor.delta_to(me);
    if d.length_sq_raw() < radius_sq {
        push.add(d)
    } else {
        push
    }
}

fn finish_motion(w: &World, (me, mut v): Motion, push: Vec2Fx) -> Motion {
    let e = &w.params.enemy;
    let seek = me
        .delta_to(w.player.pos)
        .normalize_or_zero()
        .scale(e.max_speed);
    let desired = seek.add(push.scale(e.separation));
    v = v.add(desired.sub(v).scale(e.accel));
    // The integer square root floors, so the first clamped length is max_speed + 1.
    let first_clamped = u64::from(e.max_speed.0 as u32) + 1;
    if v.length_sq_raw() >= first_clamped.saturating_mul(first_clamped) {
        v = v.normalize_or_zero().scale(e.max_speed);
    }
    // offset rebases both local coordinates into the valid range. Only
    // agents crossing the arena's chunk boundary need endpoint clamping.
    let p = me.offset(v);
    let arena = &w.params.arena;
    let inside = |axis: usize| {
        (p.chunk[axis].wrapping_sub(arena.origin_chunk[axis]) as u32) < arena.size_chunks[axis]
    };
    if inside(0) && inside(1) {
        (p, v)
    } else {
        (w.params.clamp_to_arena(p), v)
    }
}

fn step_slot(w: &World, grid: &Grid, i: usize) -> Motion {
    if w.horde.alive(i) {
        steer_one(w, grid, i)
    } else {
        (w.horde.pos(i), velocity(&w.horde, i))
    }
}

fn carry(h: &Horde, next: &mut Horde) {
    next.health.copy_from_slice(&h.health);
    next.state.copy_from_slice(&h.state);
    next.respawn_at.copy_from_slice(&h.respawn_at);
}

/// Writes the next positions and velocities into `next`; other fields are carried over unchanged.
pub fn integrate(w: &World, grid: &Grid, next: &mut Horde) {
    write_slots(w, next, |i| step_slot(w, grid, i));
}

fn write_slots(w: &World, next: &mut Horde, motion: impl Fn(usize) -> Motion) {
    carry(&w.horde, next);
    for i in 0..w.horde.state.len() {
        let (p, v) = motion(i);
        next.set_pos(i, p);
        next.vel_x[i] = v.x.0;
        next.vel_y[i] = v.y.0;
    }
}

/// `integrate` with one parallel task per slot; the result is identical.
pub fn integrate_par(w: &World, grid: &Grid, next: &mut Horde) {
    write_slots_par(w, next, |i| step_slot(w, grid, i));
}

fn write_slots_par(w: &World, next: &mut Horde, motion: impl Fn(usize) -> Motion + Sync) {
    carry(&w.horde, next);
    next.chunk_x
        .par_iter_mut()
        .zip(next.chunk_y.par_iter_mut())
        .zip(next.local_x.par_iter_mut())
        .zip(next.local_y.par_iter_mut())
        .zip(next.vel_x.par_iter_mut())
        .zip(next.vel_y.par_iter_mut())
        .enumerate()
        .for_each(|(i, (((((cx, cy), lx), ly), vx), vy))| {
            let (p, v) = motion(i);
            (*cx, *cy) = (p.chunk[0], p.chunk[1]);
            (*lx, *ly) = (p.local[0].0, p.local[1].0);
            (*vx, *vy) = (v.x.0, v.y.0);
        });
}

/// Reusable grid and scratch storage for steering with shared candidates per cell.
#[derive(Default)]
pub struct CellSteering {
    counting: CountingGrid,
    results: Vec<Motion>,
}

/// The original name for the cell-ordered steering pass.
pub type SortedSteering = CellSteering;

impl CellSteering {
    /// Rebuilds the grid from `w`, steers live entities in cell order, then writes `next` in slot order.
    pub fn integrate(&mut self, w: &World, next: &mut Horde, par: bool) {
        self.counting.build(w, par);
        self.results.resize(
            self.counting.positions.len(),
            (WorldPos::default(), Vec2Fx::ZERO),
        );
        CellPass {
            world: w,
            counting: &self.counting,
            cap: w.params.enemy.max_neighbors as usize,
            radius_sq: separation_radius_sq(w),
        }
        .write(0, &mut self.results, par);
        let slot_motion = |i: usize| {
            if w.horde.alive(i) {
                self.results[self.counting.rank[i].load(Relaxed) as usize]
            } else {
                (w.horde.pos(i), velocity(&w.horde, i))
            }
        };
        if par {
            write_slots_par(w, next, slot_motion);
        } else {
            write_slots(w, next, slot_motion);
        }
    }
}

const MOTION_CHUNK: usize = 2_048;

struct CellPass<'a> {
    world: &'a World,
    counting: &'a CountingGrid,
    cap: usize,
    radius_sq: u64,
}

impl CellPass<'_> {
    fn cell(&self, index: usize) -> u32 {
        (self.counting.grid.keys[index] >> 32) as u32
    }

    fn write(&self, start: usize, results: &mut [Motion], par: bool) {
        let grid = &self.counting.grid;
        let end = start + results.len();
        if par && results.len() > MOTION_CHUNK {
            // Split only between cells so each occupied cell builds its list once.
            let middle_cell = self.cell(start + results.len() / 2) as usize;
            let mut split = grid.cell_start[middle_cell] as usize;
            if split == start {
                split = grid.cell_end[middle_cell] as usize;
            }
            if split < end {
                let (left, right) = results.split_at_mut(split - start);
                rayon::join(
                    || self.write(start, left, par),
                    || self.write(split, right, par),
                );
                return;
            }
        }

        // One extra candidate leaves room to skip self without shortening the prefix.
        let limit = self.cap.saturating_add(1);
        // Validated scenarios cap neighbors at 64. Reserve one extra
        // position for the self skip, once per leaf rather than per cell.
        // Publicly constructed worlds may exceed the validation limit.
        let mut local = [WorldPos::default(); 65];
        let mut overflow = Vec::new();
        let storage = if limit <= local.len() {
            &mut local[..limit]
        } else {
            overflow.resize(
                limit.min(self.counting.positions.len()),
                WorldPos::default(),
            );
            overflow.as_mut_slice()
        };
        let mut first = start;
        while first < end {
            let cell = self.cell(first);
            let last = grid.cell_end[cell as usize] as usize;
            let mut used = 0;
            let mut own_offset = None;
            for range in grid.adjacent_ranges(cell) {
                if range.contains(&first) {
                    own_offset = Some(used + (first - range.start));
                }
                let n = (storage.len() - used).min(range.len());
                storage[used..used + n]
                    .copy_from_slice(&self.counting.positions[range.start..range.start + n]);
                used += n;
                if used == storage.len() {
                    break;
                }
            }

            let candidates = &storage[..used];
            let capped = &candidates[..self.cap.min(candidates.len())];
            // Amortize a common chunk check over a populated cell. When
            // both chunks agree delta_to reduces to wrapping local subtraction.
            let chunk = self.counting.positions[first].chunk;
            let local_only = last - first >= 4 && candidates.iter().all(|p| p.chunk == chunk);
            let steer = |(offset, result): (usize, &mut Motion)| {
                let k = first + offset;
                let me = self.counting.positions[k];
                let own_index = own_offset.map_or(usize::MAX, |base| base + offset);
                // If self is in the first K, consume the extra candidate when one exists.
                let (before, after) = if own_index < capped.len() {
                    (&capped[..own_index], &candidates[own_index + 1..])
                } else {
                    (capped, &[][..])
                };
                let mut push = Vec2Fx::ZERO;
                if local_only && me.chunk == chunk {
                    for list in [before, after] {
                        for neighbor in list {
                            let delta = Vec2Fx::new(
                                me.local[0].sub(neighbor.local[0]),
                                me.local[1].sub(neighbor.local[1]),
                            );
                            if delta.length_sq_raw() < self.radius_sq {
                                push = push.add(delta);
                            }
                        }
                    }
                } else {
                    for list in [before, after] {
                        for &neighbor in list {
                            push = separate(push, me, neighbor, self.radius_sq);
                        }
                    }
                }
                *result = finish_motion(self.world, (me, self.counting.velocities[k]), push);
            };
            let out = &mut results[first - start..last - start];
            if par && out.len() > MOTION_CHUNK {
                // A single large cell can share its already gathered list across workers.
                out.par_iter_mut()
                    .with_min_len(MOTION_CHUNK / 2)
                    .enumerate()
                    .for_each(steer);
            } else {
                out.iter_mut().enumerate().for_each(steer);
            }
            first = last;
        }
    }
}
