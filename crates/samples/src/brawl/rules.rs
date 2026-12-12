//! A round's rules.

use serde::Serialize;

/// The rules a round is played with, fixed when it starts because they change which ticks the fight runs on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Rules {
    /// Freeze the fight for a few ticks on every hit.
    pub hit_stop: bool,
    /// Run the fight at a quarter speed for two seconds after the round's last knockout.
    pub slow_motion: bool,
}
