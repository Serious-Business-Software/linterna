#![forbid(unsafe_code)]
//! Leaderboards, achievements and friends for Linterna games (HS). A game sets `Game::SOCIAL` and reports as it always
//! did; this crate is the host's side. [`Earned`] remembers what each player on this device earned and what their
//! platform still has to be sent.

mod earned;

pub use earned::{Earned, Unsent};
