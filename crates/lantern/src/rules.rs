//! Lantern's state and rules. Positions are maze cells (`y * width + x`, from the top-left).

use crate::maze::Maze;
use game::{Inputs, TickCtx};
use serde::Serialize;

/// Fixed ticks per second; `Lantern::TICK_RATE` is this.
pub const TICK_RATE: u32 = 60;
/// Wanderers start at least this many cells of maze distance from the player.
pub const START_GAP: u32 = 6;
/// Random stream for placing wanderers at generation.
const PLACE: u32 = 3;

/// The validated config, carried in the state because `tick` sees no config.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Params {
    pub width: u32,
    pub height: u32,
    pub loops: u32,
    pub walk_ticks: u32,
    pub run_ticks: u32,
    pub light: u32,
    pub wanderers: u32,
    pub wander_ticks: u32,
    pub noise: u32,
    pub bot: bool,
}

/// Something that moves one cell at a time: it is at `at` until a move to `next` finishes, `left` of `dur` ticks on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Mover {
    pub at: usize,
    pub next: Option<usize>,
    pub left: u32,
    pub dur: u32,
}

impl Mover {
    pub fn new(at: usize) -> Mover {
        Mover {
            at,
            next: None,
            left: 0,
            dur: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Wanderer {
    pub mover: Mover,
    /// The cell it last left, which a random walk avoids going straight back to.
    pub came_from: Option<usize>,
    /// Where the last noise it heard was made, until it gets there.
    pub target: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Phase {
    Playing,
    Escaped,
    Caught { by: u32 },
}

#[derive(Clone, Debug, Serialize)]
pub struct LanternState {
    pub params: Params,
    pub seed: u32,
    pub maze: Maze,
    pub exit: usize,
    pub player: Mover,
    pub wanderers: Vec<Wanderer>,
    /// Cells the lantern has lit at some point, which stay drawn dimly.
    pub seen: Vec<bool>,
    pub phase: Phase,
    /// Ticks played in this run, which stop counting when it ends.
    pub ticks: u32,
    /// The last noise, while its ring is shown: the cell and the ticks since it was made.
    pub ring: Option<(usize, u32)>,
}

impl LanternState {
    /// A fresh run: the maze from the seed, the player top-left, the exit bottom-right and the wanderers on random
    /// distinct cells at least `START_GAP` away from the player (fewer if not enough cells are that far).
    pub fn new(params: Params, seed: u32) -> LanternState {
        let maze = Maze::generate(params.width, params.height, params.loops, seed);
        let exit = maze.cells() - 1;
        let dist = maze.distances(&[0]);
        let mut free: Vec<usize> = (0..maze.cells())
            .filter(|&c| dist[c] >= START_GAP && c != exit)
            .collect();
        let mut wanderers = Vec::new();
        for i in 0..params.wanderers {
            if free.is_empty() {
                break;
            }
            let r = fixed::rand_below(fixed::rand(seed, 0, i, PLACE), free.len() as u32);
            wanderers.push(Wanderer {
                mover: Mover::new(free.swap_remove(r as usize)),
                came_from: None,
                target: None,
            });
        }
        LanternState {
            seen: vec![false; maze.cells()],
            params,
            seed,
            maze,
            exit,
            player: Mover::new(0),
            wanderers,
            phase: Phase::Playing,
            ticks: 0,
            ring: None,
        }
    }
}

pub fn step(_s: &mut LanternState, _inputs: &Inputs, _ctx: &mut TickCtx) {}
