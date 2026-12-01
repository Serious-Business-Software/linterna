//! The maze: a grid of cells, each with a bitset of open sides, generated from the seed by a randomised depth-first
//! search and then opened up by removing a few extra walls.

use serde::Serialize;
use std::collections::VecDeque;

pub const NORTH: u8 = 1;
pub const EAST: u8 = 2;
pub const SOUTH: u8 = 4;
pub const WEST: u8 = 8;
/// The four sides in the order every search tries them.
pub const SIDES: [u8; 4] = [NORTH, EAST, SOUTH, WEST];
/// What `distances` gives for a cell that cannot be reached.
pub const FAR: u32 = u32::MAX;
/// Random streams used at generation.
const CARVE: u32 = 1;
const LOOPS: u32 = 2;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Maze {
    pub width: u32,
    pub height: u32,
    /// Open sides per cell, row by row from the top-left (cell `y * width + x`, y down).
    pub open: Vec<u8>,
}

fn opposite(side: u8) -> u8 {
    match side {
        NORTH => SOUTH,
        EAST => WEST,
        SOUTH => NORTH,
        _ => EAST,
    }
}

/// The `n`-th random number of `stream` at generation: the counter-based rand at tick 0, as `TickCtx::rand` gives it.
fn draw(seed: u32, stream: u32, n: u32, below: usize) -> usize {
    fixed::rand_below(fixed::rand(seed, 0, n, stream), below as u32) as usize
}

impl Maze {
    pub fn cells(&self) -> usize {
        self.open.len()
    }

    /// The grid neighbour of `cell` across `side`, wall or not.
    pub fn neighbour(&self, cell: usize, side: u8) -> Option<usize> {
        let (w, h) = (self.width as usize, self.height as usize);
        let (x, y) = (cell % w, cell / w);
        match side {
            NORTH if y > 0 => Some(cell - w),
            EAST if x + 1 < w => Some(cell + 1),
            SOUTH if y + 1 < h => Some(cell + w),
            WEST if x > 0 => Some(cell - 1),
            _ => None,
        }
    }

    /// The cell across `side` when that side is open.
    pub fn step(&self, cell: usize, side: u8) -> Option<usize> {
        if self.open[cell] & side == 0 {
            return None;
        }
        self.neighbour(cell, side)
    }

    /// The open neighbours of `cell`, in `SIDES` order.
    pub fn exits(&self, cell: usize) -> impl Iterator<Item = usize> + '_ {
        SIDES.into_iter().filter_map(move |s| self.step(cell, s))
    }

    fn carve(&mut self, cell: usize, side: u8) -> Option<usize> {
        let n = self.neighbour(cell, side)?;
        self.open[cell] |= side;
        self.open[n] |= opposite(side);
        Some(n)
    }

    /// Maze distance from the nearest of `from` to every cell (`FAR` when unreachable), by breadth-first search.
    pub fn distances(&self, from: &[usize]) -> Vec<u32> {
        let mut dist = vec![FAR; self.cells()];
        let mut queue = VecDeque::new();
        for &c in from {
            if dist[c] == FAR {
                dist[c] = 0;
                queue.push_back(c);
            }
        }
        while let Some(c) = queue.pop_front() {
            for n in self.exits(c) {
                if dist[n] == FAR {
                    dist[n] = dist[c] + 1;
                    queue.push_back(n);
                }
            }
        }
        dist
    }

    /// The interior walls still standing, as (cell, `EAST` or `SOUTH`), in cell order.
    pub fn walls(&self) -> Vec<(usize, u8)> {
        let mut out = Vec::new();
        for c in 0..self.cells() {
            for s in [EAST, SOUTH] {
                if self.open[c] & s == 0 && self.neighbour(c, s).is_some() {
                    out.push((c, s));
                }
            }
        }
        out
    }

    /// A perfect maze from a randomised depth-first search from the top-left cell, then `loops` more walls removed
    /// (fewer if not that many are left). The same seed always gives the same maze.
    pub fn generate(width: u32, height: u32, loops: u32, seed: u32) -> Maze {
        let mut m = Maze {
            width,
            height,
            open: vec![0; (width * height) as usize],
        };
        let mut visited = vec![false; m.cells()];
        visited[0] = true;
        let mut stack = vec![0usize];
        let mut n = 0;
        while let Some(&c) = stack.last() {
            let fresh: Vec<u8> = SIDES
                .into_iter()
                .filter(|&s| m.neighbour(c, s).is_some_and(|x| !visited[x]))
                .collect();
            if fresh.is_empty() {
                stack.pop();
                continue;
            }
            let side = fresh[draw(seed, CARVE, n, fresh.len())];
            n += 1;
            if let Some(next) = m.carve(c, side) {
                visited[next] = true;
                stack.push(next);
            }
        }
        let mut walls = m.walls();
        for i in 0..loops {
            if walls.is_empty() {
                break;
            }
            let (c, s) = walls.swap_remove(draw(seed, LOOPS, i, walls.len()));
            m.carve(c, s);
        }
        m
    }
}
