//! Lantern's state and rules. Positions are maze cells (`y * width + x`, from the top-left).

use crate::maze::{EAST, Maze, NORTH, SOUTH, WEST};
use game::probe::json;
use game::{Inputs, TickCtx, buttons};
use serde::Serialize;

/// Fixed ticks per second; `Lantern::TICK_RATE` is this.
pub const TICK_RATE: u32 = 60;
/// `LanternConfig::start_gap`'s default: wanderers start at least this many cells of maze distance from the player.
pub const START_GAP: u32 = 6;
/// Random stream for placing wanderers at generation.
const PLACE: u32 = 3;
/// Random stream for a wanderer's next cell when it has no target.
const WANDER: u32 = 4;
/// How many ticks a noise ring is shown.
pub const RING_TICKS: u32 = 20;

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
    pub start_gap: u32,
    pub wander_ticks: u32,
    pub noise: u32,
    pub bot: bool,
    /// Drawing only; see `LanternConfig::art`.
    pub art: bool,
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

    /// The cells it occupies: where it is and, during a move, where it is going.
    pub fn cells(&self) -> impl Iterator<Item = usize> {
        std::iter::once(self.at).chain(self.next)
    }

    fn start(&mut self, to: usize, ticks: u32) {
        self.next = Some(to);
        self.left = ticks;
        self.dur = ticks;
    }

    /// One tick of the current move; true when it arrives.
    fn advance(&mut self) -> bool {
        let Some(to) = self.next else { return false };
        self.left = self.left.saturating_sub(1);
        if self.left > 0 {
            return false;
        }
        self.at = to;
        self.next = None;
        true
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
    /// distinct cells at least `start_gap` away from the player (fewer if not enough cells are that far).
    pub(crate) fn new(params: Params, seed: u32) -> LanternState {
        let maze = Maze::generate(params.width, params.height, params.loops, seed);
        let exit = maze.cells() - 1;
        let dist = maze.distances(&[0]);
        let mut free: Vec<usize> = (0..maze.cells())
            .filter(|&c| dist[c] >= params.start_gap && c != exit)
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
        let mut s = LanternState {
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
        };
        s.remember();
        s
    }

    fn remember(&mut self) {
        let light = lit(self);
        for (seen, lit) in self.seen.iter_mut().zip(light) {
            *seen |= lit;
        }
    }
}

/// The cell nearest where a mover is drawn: `at` for the first half of a move, then `next`.
pub fn nearest_cell(m: &Mover) -> usize {
    match m.next {
        Some(next) if m.dur - m.left >= m.dur / 2 => next,
        _ => m.at,
    }
}

/// The cells the lantern lights: within `light` cells of maze distance of the cells the player occupies.
pub fn lit(s: &LanternState) -> Vec<bool> {
    let radius = s.params.light;
    // Unreachable cells in Maze::distances use u32::MAX.
    if radius == u32::MAX {
        return vec![true; s.maze.cells()];
    }
    let mut light = vec![false; s.maze.cells()];
    let mut queue = Vec::new();
    for c in s.player.cells() {
        if !light[c] {
            light[c] = true;
            queue.push(c);
        }
    }
    // Expand both endpoints together during a move. Freeze the end of
    // each distance layer so newly lit cells wait for the next layer.
    let mut first = 0;
    for _ in 0..radius {
        let end = queue.len();
        if end == first {
            break;
        }
        for i in first..end {
            for n in s.maze.exits(queue[i]) {
                if !light[n] {
                    light[n] = true;
                    queue.push(n);
                }
            }
        }
        first = end;
    }
    light
}

pub fn step(s: &mut LanternState, inputs: &Inputs, ctx: &mut TickCtx) {
    if s.phase != Phase::Playing {
        if inputs
            .players
            .iter()
            .any(|p| p.buttons & buttons::START != 0)
        {
            *s = LanternState::new(s.params.clone(), s.seed);
        }
        return;
    }
    s.ticks += 1;
    s.ring = s
        .ring
        .and_then(|(c, age)| (age + 1 < RING_TICKS).then_some((c, age + 1)));
    let player_was = s.player.at;
    let wanderers_were: Vec<usize> = s.wanderers.iter().map(|w| w.mover.at).collect();
    move_player(s, inputs, ctx);
    for i in 0..s.wanderers.len() {
        move_wanderer(s, i, ctx);
    }
    s.remember();
    // After both have moved: a wanderer on the player's cell, or the two swapped cells this tick.
    let p = s.player.at;
    let catcher = s
        .wanderers
        .iter()
        .zip(&wanderers_were)
        .position(|(w, &was)| w.mover.at == p || (w.mover.at == player_was && was == p));
    if let Some(by) = catcher {
        s.phase = Phase::Caught { by: by as u32 };
        ctx.emit("caught", by as u32, s.ticks as i32);
    } else if s.player.at == s.exit && s.player.next.is_none() {
        s.phase = Phase::Escaped;
        ctx.emit("escaped", 0, s.ticks as i32);
    }
}

/// The cell the input asks to move to: the first open side of the horizontal then the vertical direction (y up), from
/// player 1's axes, or player 2's when player 1's are neutral, and whether the action button is held.
fn wanted(s: &LanternState, inputs: &Inputs) -> (Option<usize>, bool) {
    if s.params.bot {
        return (crate::bot::next_cell(s), false);
    }
    let pad = &inputs.players[..2];
    let axis = pad.iter().map(|p| p.axis).find(|a| *a != [0, 0]);
    let [x, y] = axis.unwrap_or_default();
    let sides = [(x > 0, EAST), (x < 0, WEST), (y > 0, NORTH), (y < 0, SOUTH)];
    let to = sides
        .into_iter()
        .filter(|(on, _)| *on)
        .find_map(|(_, side)| s.maze.step(s.player.at, side));
    let run = pad.iter().any(|p| p.buttons & buttons::ACTION != 0);
    (to, run)
}

fn move_player(s: &mut LanternState, inputs: &Inputs, ctx: &mut TickCtx) {
    if s.player.next.is_none() {
        let (to, run) = wanted(s, inputs);
        if let Some(to) = to {
            let p = &s.params;
            s.player
                .start(to, if run { p.run_ticks } else { p.walk_ticks });
            if run {
                noise(s, s.player.at, ctx);
            }
        }
    }
    s.player.advance();
}

/// Every wanderer within `noise` cells of maze distance of `cell` heads for it.
fn noise(s: &mut LanternState, cell: usize, ctx: &mut TickCtx) {
    ctx.emit("noise", cell as u32, 0);
    s.ring = Some((cell, 0));
    let dist = s.maze.distances(&[cell]);
    for (i, w) in s.wanderers.iter_mut().enumerate() {
        if dist[w.mover.at] <= s.params.noise {
            w.target = Some(cell);
            ctx.emit("heard", i as u32, cell as i32);
        }
    }
}

/// With a target, one step along the shortest maze path to it; otherwise a random open neighbour, avoiding the cell
/// it just left unless that is the only one.
/// A wanderer's next cell from `at`. With a target (other than `at`), one step along the shortest path to it, taking
/// the first of north, east, south and west that is on one. Without, the open neighbour `r` picks, never `came_from`
/// unless that is the only way out.
pub fn wanderer_step(
    maze: &Maze,
    at: usize,
    came_from: Option<usize>,
    target: Option<usize>,
    r: u32,
) -> Option<usize> {
    if let Some(t) = target.filter(|&t| t != at) {
        let dist = maze.distances(&[t]);
        return maze.exits(at).find(|&n| dist[n] + 1 == dist[at]);
    }
    let mut open: Vec<usize> = maze.exits(at).collect();
    if open.len() > 1 {
        open.retain(|&c| Some(c) != came_from);
    }
    open.get(fixed::rand_below(r, open.len() as u32) as usize)
        .copied()
}

fn move_wanderer(s: &mut LanternState, i: usize, ctx: &mut TickCtx) {
    let w = &s.wanderers[i];
    if w.mover.next.is_none() {
        let at = w.mover.at;
        let r = ctx.rand(WANDER, i as u32);
        let (came_from, target) = (w.came_from, w.target);
        let to = wanderer_step(&s.maze, at, came_from, target, r);
        // What a replay query sees of this choice (`{"probes": {"kind": "wanderer.step"}}`): where it stood, the cell
        // it avoids, the noise it heads for, its random roll and the cell it chose (null when it stays).
        ctx.probe(
            "wanderer.step",
            i as u32,
            || json!({"at": at, "came_from": came_from, "target": target, "roll": r, "chose": to}),
        );
        let w = &mut s.wanderers[i];
        if w.target == Some(at) {
            w.target = None;
        }
        if let Some(to) = to {
            w.mover.start(to, s.params.wander_ticks);
        }
    }
    let w = &mut s.wanderers[i];
    let from = w.mover.at;
    if w.mover.advance() {
        w.came_from = Some(from);
        if w.target == Some(w.mover.at) {
            w.target = None;
        }
    }
}
