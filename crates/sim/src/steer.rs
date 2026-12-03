//! Steering and integration: seek the player, separate from capped neighbors, then move.

use crate::grid::{Grid, build_grid_with, cell_of};
use crate::world::{Horde, World};
use fixed::{Fx, Vec2Fx, WorldPos};
use rayon::prelude::*;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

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
    steer(
        w,
        grid,
        cell_of(&w.params, me),
        (me, velocity(&w.horde, i)),
        &grid.keys,
        |_, key| slot(*key) == i,
        |key| w.horde.pos(slot(*key)),
    )
}

fn steer<T>(
    w: &World,
    grid: &Grid,
    cell: u32,
    (me, mut v): Motion,
    items: &[T],
    is_self: impl Fn(usize, &T) -> bool,
    position: impl Fn(&T) -> WorldPos,
) -> Motion {
    let e = &w.params.enemy;
    let r2 = u64::from(e.radius.0.wrapping_mul(2) as u32);
    let seek = me
        .delta_to(w.player.pos)
        .normalize_or_zero()
        .scale(e.max_speed);
    let mut push = Vec2Fx::ZERO;
    scan(grid, cell, e.max_neighbors, items, is_self, |item| {
        let d = position(item).delta_to(me);
        if d.length_sq_raw() < r2 * r2 {
            push = push.add(d);
        }
    });
    let desired = seek.add(push.scale(e.separation));
    v = v.add(desired.sub(v).scale(e.accel));
    // The integer square root floors, so the first clamped length is max_speed + 1.
    let first_clamped = u64::from(e.max_speed.0 as u32) + 1;
    if v.length_sq_raw() >= first_clamped.saturating_mul(first_clamped) {
        v = v.normalize_or_zero().scale(e.max_speed);
    }
    (w.params.clamp_to_arena(me.offset(v)), v)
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

/// Reusable grid and scratch storage for cell-ordered steering.
#[derive(Default)]
pub struct SortedSteering {
    grid: Grid,
    positions: Vec<WorldPos>,
    velocities: Vec<Vec2Fx>,
    rank: Vec<AtomicU32>,
    results: Vec<Motion>,
}

impl SortedSteering {
    fn build(&mut self, w: &World, par: bool) {
        build_grid_with(w, &mut self.grid, par);
        let keys = &self.grid.keys;
        let alive = keys.partition_point(|key| key >> 32 != u64::from(u32::MAX));
        let keys = &keys[..alive];
        let h = &w.horde;
        self.rank.resize_with(h.state.len(), AtomicU32::default);
        let rank = &self.rank;
        let gather = |(k, &key): (usize, &u64)| {
            let i = slot(key);
            // Each live slot appears once. The join completes all writes before scatter starts.
            rank[i].store(k as u32, Relaxed);
            (h.pos(i), velocity(h, i))
        };
        if par {
            keys.par_iter()
                .with_min_len(1024)
                .enumerate()
                .map(gather)
                .unzip_into_vecs(&mut self.positions, &mut self.velocities);
        } else {
            self.positions.clear();
            self.velocities.clear();
            self.positions.reserve(alive);
            self.velocities.reserve(alive);
            for (pos, vel) in keys.iter().enumerate().map(gather) {
                self.positions.push(pos);
                self.velocities.push(vel);
            }
        }
    }

    /// Rebuilds the grid from `w`, steers live entities in cell order, then writes `next` in slot order.
    pub fn integrate(&mut self, w: &World, next: &mut Horde, par: bool) {
        self.build(w, par);
        let positions = &self.positions;
        let velocities = &self.velocities;
        let grid = &self.grid;
        let sorted_motion = |(k, (&pos, &vel))| {
            steer(
                w,
                grid,
                (grid.keys[k] >> 32) as u32,
                (pos, vel),
                positions,
                |j, _| j == k,
                |p| *p,
            )
        };
        if par {
            positions
                .par_iter()
                .zip(velocities)
                .with_min_len(1024)
                .enumerate()
                .map(sorted_motion)
                .collect_into_vec(&mut self.results);
        } else {
            self.results.clear();
            self.results.extend(
                positions
                    .iter()
                    .zip(velocities)
                    .enumerate()
                    .map(sorted_motion),
            );
        }
        let slot_motion = |i: usize| {
            if w.horde.alive(i) {
                self.results[self.rank[i].load(Relaxed) as usize]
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
