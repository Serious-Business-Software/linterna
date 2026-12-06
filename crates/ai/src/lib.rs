#![forbid(unsafe_code)]
//! Deterministic AI helpers for Linterna games: state machines, behaviour trees, a typed
//! blackboard and fixed-point utility scoring. Everything in a per-agent runtime is
//! serializable and hashable, and no helper uses floating point or unordered iteration.

pub mod state;

pub use state::{MachineState, StateMachine, TransitionError, TransitionRecord};
