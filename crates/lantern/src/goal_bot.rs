//! `LanternPathfinder`, Lantern's goal bot (design by goals): the logic of [`crate::bot::next_cell`] as a player's
//! axis, so the skill layer can make it human.

use crate::maze::{EAST, NORTH, SOUTH, WEST};
use crate::{Lantern, LanternConfig, LanternState};
use fixed::Rng;
use goals::{Bot, Intent};

/// Walks the shortest path to the exit and steps back from a visible wanderer just ahead.
pub struct LanternPathfinder;

impl Bot<Lantern> for LanternPathfinder {
    fn start(_config: &LanternConfig, _state: &LanternState, _slot: u8) -> LanternPathfinder {
        LanternPathfinder
    }

    fn intent(&mut self, state: &LanternState, _tick: u32, _rng: &mut Rng) -> Intent {
        let mut intent = Intent::default();
        let Some(to) = crate::bot::next_cell(state) else {
            return intent;
        };
        let sides = [
            (EAST, [1, 0]),
            (WEST, [-1, 0]),
            (NORTH, [0, 1]),
            (SOUTH, [0, -1]),
        ];
        let at = state.player.at;
        if let Some((_, axis)) = sides
            .into_iter()
            .find(|(side, _)| state.maze.step(at, *side) == Some(to))
        {
            intent.player.axis = axis;
        }
        intent
    }
}
