//! Greedy bot policy: quiet like sneaky, but keeps looting house after house until full, even at night.

use super::actions::Action;
use super::grid::{NavGrid, Obs};
use super::sneaky::{self, SneakyMem};

#[derive(Default)]
pub struct GreedyMem {
    inner: SneakyMem,
}

pub fn decide(grid: &NavGrid, obs: &Obs, mem: &mut GreedyMem) -> Action {
    sneaky::decide(grid, obs, &mut mem.inner, true)
}
