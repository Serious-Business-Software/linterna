//! Aiming and flight: integer trigonometry for the launcher, and a shot moved in short substeps that bounces
//! off the side walls and stops when it touches the ceiling or a ball.

use super::grid::{COLS, Grid, neighbors};
use linterna::game::serde_fx;
use linterna::prelude::*;
use serde::Serialize;

/// A ball's radius; balls are one unit across.
pub const RADIUS: Fx = Fx(Fx::ONE.raw() / 2);
/// The distance between rows, sqrt(3)/2 units, so touching balls in neighbouring rows are one unit apart.
pub const ROW_HEIGHT: Fx = Fx(56756);
/// The playfield's width: one even row of balls.
pub const WIDTH: Fx = Fx::from_int(COLS as i32);
/// The launcher's centre, below the grid.
pub const LAUNCHER: Vec2Fx = Vec2Fx::new(Fx(WIDTH.raw() / 2), Fx(-27 * Fx::ONE.raw() / 2));
/// Aim limits in tenths of a degree, counterclockwise from the right; 900 is straight up.
pub const AIM_MIN: i32 = 100;
pub const AIM_MAX: i32 = 1700;
pub const AIM_UP: i32 = 900;
/// A shot stops when its centre comes this close to a ball's centre (a little under one diameter).
const TOUCH: Fx = Fx(Fx::ONE.raw() * 85 / 100);
/// The longest substep, short enough that a shot cannot pass through a ball between checks.
const SUBSTEP: i32 = Fx::ONE.raw() / 5;

/// The ceiling's height after `presses` drops; it starts at 0 and moves down one row per drop.
pub fn ceiling(presses: u32) -> Fx {
    Fx(-(presses as i32) * ROW_HEIGHT.raw())
}

/// The centre of a grid cell when the ceiling has dropped `presses` times.
pub fn cell_center(row: usize, col: usize, presses: u32) -> Vec2Fx {
    let shift = if row % 2 == 1 { RADIUS } else { Fx::ZERO };
    let x = Fx::from_int(col as i32) + RADIUS + shift;
    let y = ceiling(presses) - RADIUS - Fx(row as i32 * ROW_HEIGHT.raw());
    Vec2Fx::new(x, y)
}

/// The sine of `tenths` tenths of a degree, for `-1800..=1800`, by Bhaskara's rational approximation
/// (within 0.002 of the true value, exactly 0 and 1 at the axes).
pub fn sin(tenths: i32) -> Fx {
    if tenths < 0 {
        return -sin(-tenths);
    }
    let p = i64::from(tenths) * (1800 - i64::from(tenths));
    Fx((4 * p * i64::from(Fx::ONE.raw()) / (4_050_000 - p)) as i32)
}

/// The cosine of `tenths` tenths of a degree, for `-900..=2700`.
pub fn cos(tenths: i32) -> Fx {
    sin(900 - tenths)
}

/// The unit direction the launcher points at for an aim angle.
pub fn direction(aim: i32) -> Vec2Fx {
    Vec2Fx::new(cos(aim), sin(aim))
}

/// A ball in flight.
#[derive(Clone, Debug, Serialize)]
pub struct Shot {
    #[serde(with = "serde_fx::vec2")]
    pub pos: Vec2Fx,
    #[serde(with = "serde_fx::vec2")]
    pub vel: Vec2Fx,
    pub color: u8,
}

impl Shot {
    /// Moves one tick in substeps. True when the shot touched the ceiling or a ball and stopped.
    pub fn fly(&mut self, grid: &Grid, presses: u32) -> bool {
        let speed = self.vel.x.raw().abs().max(self.vel.y.raw().abs());
        let steps = i64::from(((speed + SUBSTEP - 1) / SUBSTEP).max(1));
        for i in 0..steps {
            // Each substep takes its share of the tick's motion, so the shares add up to the velocity exactly.
            let share = |v: Fx| {
                let v = i64::from(v.raw());
                Fx((v * (i + 1) / steps - v * i / steps) as i32)
            };
            self.pos += Vec2Fx::new(share(self.vel.x), share(self.vel.y));
            self.bounce();
            if self.touching(grid, presses) {
                return true;
            }
        }
        false
    }

    /// Reflects off a side wall: the overshoot is mirrored back inside and the sideways speed reversed.
    fn bounce(&mut self) {
        let right = WIDTH - RADIUS;
        if self.pos.x < RADIUS {
            self.pos.x = RADIUS + RADIUS - self.pos.x;
            self.vel.x = -self.vel.x;
        } else if self.pos.x > right {
            self.pos.x = right + right - self.pos.x;
            self.vel.x = -self.vel.x;
        }
    }

    fn touching(&self, grid: &Grid, presses: u32) -> bool {
        if self.pos.y + RADIUS >= ceiling(presses) {
            return true;
        }
        let reach = (TOUCH.raw() as u64).pow(2);
        Grid::positions().any(|(r, c)| {
            grid.get(r, c) != 0 && (self.pos - cell_center(r, c, presses)).length_sq_raw() < reach
        })
    }

    /// Where the shot comes to rest: the nearest empty cell under the ceiling or beside a ball, the first in
    /// row order on a tie. `None` when no cell is free.
    pub fn snap(&self, grid: &Grid, presses: u32) -> Option<(usize, usize)> {
        let held = |r: usize, c: usize| {
            r == 0
                || neighbors(r, c)
                    .iter()
                    .any(|&(nr, nc)| grid.get(nr, nc) != 0)
        };
        Grid::positions()
            .filter(|&(r, c)| grid.get(r, c) == 0 && held(r, c))
            .min_by_key(|&(r, c)| (self.pos - cell_center(r, c, presses)).length_sq_raw())
    }
}
