//! Bots (rules 4 and 5): a game's own competent player, made human by the skill layer, and the seeds of a run
//! (rule 9).

pub use crate::skill::Intent;
use fixed::{Rng, rand};
use game::Game;

/// A player for goal runs. Implementations follow the determinism rules of a game tick: no floats, no clocks, no
/// `HashMap` iteration, no threads and no global state; randomness only from `rng`.
pub trait Bot<G: Game>: Send + 'static {
    /// A fresh bot for a run, given the run's config, its starting state and the player slot it plays (0 to 3).
    fn start(config: &G::Config, state: &G::State, slot: u8) -> Self
    where
        Self: Sized;
    /// The bot's intent for tick `tick`, seeing the state before that tick (the state a player sees).
    fn intent(&mut self, state: &G::State, tick: u32, rng: &mut Rng) -> Intent;
}

/// The stream of a run's game seed (part of the format: changing it is a new file version).
pub const STREAM_GAME: u32 = 0x474F_0001;
/// The stream of a run's bot seeds.
pub const STREAM_BOT: u32 = 0x474F_0002;
/// The stream that picks which remote items are re-checked locally (rule 21).
pub const STREAM_SAMPLE: u32 = 0x474F_0003;

/// The game seed of run `run`: independent of the candidate and the profile, so every candidate and profile meets
/// the same levels (rule 23).
pub fn game_seed(file_seed: u32, run: u32) -> u32 {
    rand(file_seed, run, 0, STREAM_GAME)
}

/// The bot seed of run `run` for player slot `slot`. The bot's own `Rng` is stream `slot` of it and the skill layer's
/// is stream `slot + 4`.
pub fn bot_seed(file_seed: u32, run: u32, slot: u8) -> u32 {
    rand(file_seed, run, u32::from(slot), STREAM_BOT)
}
