//! Steering and integration: seek the player, separate from capped neighbors, then move.

use crate::grid::{Grid, cell_of};
use crate::world::{Horde, World};
use fixed::{Vec2Fx, WorldPos};
use rayon::prelude::*;

/// Visits neighbors in the pinned order (3x3 cells, dy then dx, ascending sorted index), skipping
/// `i` and stopping at `max_neighbors`. Returns how many were visited.
fn scan(w: &World, grid: &Grid, i: usize, mut visit: impl FnMut(usize)) -> u32 {
    let cap = w.params.enemy.max_neighbors;
    let cell = cell_of(&w.params, w.horde.pos(i));
    let (cx, cy) = ((cell % grid.width) as i64, (cell / grid.width) as i64);
    let mut n = 0;
    for dy in -1..=1i64 {
        for dx in -1..=1i64 {
            let (x, y) = (cx + dx, cy + dy);
            if x < 0 || y < 0 || x >= i64::from(grid.width) || y >= i64::from(grid.height) {
                continue;
            }
            let c = (y as usize) * grid.width as usize + x as usize;
            for k in grid.cell_start[c]..grid.cell_end[c] {
                let j = grid.keys[k as usize] as u32 as usize;
                if j == i {
                    continue;
                }
                if n == cap {
                    return n;
                }
                n += 1;
                visit(j);
            }
        }
    }
    n
}

/// How many neighbors slot `i` considers this tick (at most `max_neighbors`).
pub fn neighbors_considered(w: &World, grid: &Grid, i: usize) -> u32 {
    scan(w, grid, i, |_| {})
}

/// New position and velocity of alive slot `i`, read from the previous state only.
pub fn steer_one(w: &World, grid: &Grid, i: usize) -> (WorldPos, Vec2Fx) {
    let e = &w.params.enemy;
    let me = w.horde.pos(i);
    let mut v = Vec2Fx::new(fixed::Fx(w.horde.vel_x[i]), fixed::Fx(w.horde.vel_y[i]));
    let r2 = u64::from(e.radius.0.wrapping_mul(2) as u32);
    let seek = me
        .delta_to(w.player.pos)
        .normalize_or_zero()
        .scale(e.max_speed);
    let mut push = Vec2Fx::ZERO;
    scan(w, grid, i, |j| {
        let d = w.horde.pos(j).delta_to(me);
        if d.length_sq_raw() < r2 * r2 {
            push = push.add(d);
        }
    });
    let desired = seek.add(push.scale(e.separation));
    v = v.add(desired.sub(v).scale(e.accel));
    if v.length_raw() > e.max_speed.0 as u32 {
        v = v.normalize_or_zero().scale(e.max_speed);
    }
    (w.params.clamp_to_arena(me.offset(v)), v)
}

fn step_slot(w: &World, grid: &Grid, i: usize) -> (WorldPos, [i32; 2]) {
    if w.horde.alive(i) {
        let (p, v) = steer_one(w, grid, i);
        (p, [v.x.0, v.y.0])
    } else {
        (w.horde.pos(i), [w.horde.vel_x[i], w.horde.vel_y[i]])
    }
}

fn carry(h: &Horde, next: &mut Horde) {
    next.health.copy_from_slice(&h.health);
    next.state.copy_from_slice(&h.state);
    next.respawn_at.copy_from_slice(&h.respawn_at);
}

/// Writes the next positions and velocities into `next`; other fields are carried over unchanged.
pub fn integrate(w: &World, grid: &Grid, next: &mut Horde) {
    carry(&w.horde, next);
    for i in 0..w.horde.state.len() {
        let (p, v) = step_slot(w, grid, i);
        next.set_pos(i, p);
        next.vel_x[i] = v[0];
        next.vel_y[i] = v[1];
    }
}

/// `integrate` with one parallel task per slot; the result is identical.
pub fn integrate_par(w: &World, grid: &Grid, next: &mut Horde) {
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
            let (p, v) = step_slot(w, grid, i);
            (*cx, *cy) = (p.chunk[0], p.chunk[1]);
            (*lx, *ly) = (p.local[0].0, p.local[1].0);
            (*vx, *vy) = (v[0], v[1]);
        });
}
