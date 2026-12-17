//! Library code the conformance tests share: `Corridor`, a small game with a known answer, and its bot; and the suite
//! every executor runs.

pub mod corridor;
pub mod executor;

pub use corridor::{Corridor, CorridorBot, CorridorConfig, CorridorState};
