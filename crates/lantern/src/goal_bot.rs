//! `LanternPathfinder`, Lantern's goal bot (design by goals): it walks the shortest path to the exit and steps back
//! from a visible wanderer, as [`crate::bot::next_cell`] does, but chooses its stick direction for a player whose
//! input lands late (the skill layer delays every intent by the player's reaction time, decision 2).
//!
//! The game moves the player, whenever it stands in a cell, to the first open side of the stick's horizontal part and
//! then its vertical part. So one held direction, a diagonal especially, can carry the player down a corridor and
//! round its turn. The bot picks the direction that follows the most of the path ahead from the cell where the
//! player's next choice is made (among equals, one that stops at a wall rather than strays). It holds that direction
//! while holding it is safe: it stops at a wall where the path leaves it, or it strays only at least `FAR` cells
//! ahead (48 ticks of walking, longer than every preset's reaction time, if not always its reaction and hesitation
//! together). Otherwise a late change could turn the
//! player into a side passage, so the bot lets go, waits until the player stands, then pulses the stick and waits to
//! see the player arrive before the next pulse: one cell at a time, whatever the delay, until the direction is safe to
//! hold again. A pulse the player's hesitation swallows is lost, so the bot lengthens its pulses after a lost one and
//! shortens them after one that carried the player two cells. Like a careful person, it slows down before a turn it
//! cannot make blind.

use crate::maze::{EAST, NORTH, SOUTH, WEST};
use crate::{Lantern, LanternConfig, LanternState};
use fixed::Rng;
use goals::{Bot, Intent};

/// How many cells of path ahead the bot weighs.
const LOOKAHEAD: usize = 12;
/// A direction that strays this many cells ahead or more is held: tuned on empty mazes (6 beat 9 and 12).
const FAR: usize = 6;
/// How long the bot waits for a pulse to move the player before it counts the pulse as lost.
const WAIT: u32 = 120;
/// The longest pulse, in ticks.
const MAX_PULSE: u32 = 32;

/// The eight stick directions, then still.
const AXES: [[i8; 2]; 8] = [
    [1, 0],
    [-1, 0],
    [0, 1],
    [0, -1],
    [1, 1],
    [1, -1],
    [-1, 1],
    [-1, -1],
];

/// Walks to the exit (see the module documentation).
pub struct LanternPathfinder {
    /// The last pulse: the cell it started from and its tick.
    pulse: Option<(usize, u32)>,
    /// How many ticks a pulse holds the stick: doubled when one is lost, halved when one carries the player too far.
    length: u32,
    /// Ticks the current pulse still holds.
    holding: u32,
}

impl Bot<Lantern> for LanternPathfinder {
    fn start(_config: &LanternConfig, _state: &LanternState, _slot: u8) -> LanternPathfinder {
        LanternPathfinder {
            pulse: None,
            length: 1,
            holding: 0,
        }
    }

    fn intent(&mut self, state: &LanternState, tick: u32, _rng: &mut Rng) -> Intent {
        let mut intent = Intent::default();
        intent.player.axis = match plan(state) {
            Plan::Hold(axis) => {
                (self.pulse, self.holding) = (None, 0);
                axis
            }
            Plan::Creep(axis) => self.creep(state, tick, axis),
            Plan::Still => [0, 0],
        };
        intent
    }
}

impl LanternPathfinder {
    /// One pulse of `axis` at a time, each from a standing player, the next only once the last has moved the player
    /// or `WAIT` ticks have shown it was lost.
    fn creep(&mut self, state: &LanternState, tick: u32, axis: [i8; 2]) -> [i8; 2] {
        if self.holding > 0 {
            self.holding -= 1;
            return axis;
        }
        let at = state.player.at;
        if state.player.next.is_some() {
            return [0, 0];
        }
        match self.pulse {
            Some((from, t)) if from == at && tick.wrapping_sub(t) < WAIT => return [0, 0],
            Some((from, _)) if from == at => self.length = (self.length * 2).min(MAX_PULSE),
            Some((from, _)) if !state.maze.exits(from).any(|n| n == at) => {
                self.length = (self.length / 2).max(1)
            }
            _ => {}
        }
        self.pulse = Some((at, tick));
        self.holding = self.length - 1;
        axis
    }
}

enum Plan {
    Hold([i8; 2]),
    Creep([i8; 2]),
    Still,
}

/// The cell the game moves the player to from `at` with the stick at `axis`, as the game's input rule reads it.
fn moved(state: &LanternState, at: usize, [x, y]: [i8; 2]) -> Option<usize> {
    let sides = [(x > 0, EAST), (x < 0, WEST), (y > 0, NORTH), (y < 0, SOUTH)];
    sides
        .into_iter()
        .filter(|(on, _)| *on)
        .find_map(|(_, side)| state.maze.step(at, side))
}

fn plan(state: &LanternState) -> Plan {
    let (at, next) = (state.player.at, state.player.next);
    let to_exit = state.maze.distances(&[state.exit]);
    let ahead = |c: usize| state.maze.exits(c).find(|&n| to_exit[n] + 1 == to_exit[c]);
    let Some(wanted) = crate::bot::next_cell(state) else {
        return Plan::Still;
    };
    if Some(wanted) != ahead(at) {
        // Stepping back from a wanderer: one cell, now.
        let away = AXES[..4]
            .iter()
            .copied()
            .find(|&a| moved(state, at, a) == Some(wanted));
        return away.map_or(Plan::Still, Plan::Hold);
    }
    // The path from the cell where the next choice is made: the one being entered, or this one.
    let mut path = vec![next.unwrap_or(at)];
    while path.len() <= LOOKAHEAD {
        match ahead(path[path.len() - 1]) {
            Some(n) => path.push(n),
            None => break,
        }
    }
    // Cells of path followed, and whether holding on then stops (a wall, or the exit) rather than strays.
    let follow = |a: [i8; 2]| {
        let followed = (0..path.len() - 1)
            .take_while(|&k| moved(state, path[k], a) == Some(path[k + 1]))
            .count();
        let stops = followed + 1 == path.len() || moved(state, path[followed], a).is_none();
        (followed, stops)
    };
    let best = AXES
        .iter()
        .copied()
        .map(|a| (follow(a), a))
        .filter(|((followed, _), _)| *followed > 0)
        .max_by_key(|&((followed, stops), a)| (followed, stops, std::cmp::Reverse(a)));
    match best {
        None => Plan::Still,
        Some(((followed, stops), a)) if stops || followed >= FAR => Plan::Hold(a),
        Some((_, a)) => Plan::Creep(a),
    }
}
