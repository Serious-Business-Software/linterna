#![forbid(unsafe_code)]
//! Deterministic AI helpers for Linterna games: state machines, behaviour trees, a typed
//! blackboard and fixed-point utility scoring. Everything in a per-agent runtime is
//! serializable and hashable, and no helper uses floating point or unordered iteration.

pub mod behavior;
pub mod blackboard;
mod serde_fx;
pub mod state;
pub mod utility;

pub use behavior::{
    BehaviorTree, BehaviorTree as BehaviourTree, Leaf, ParallelPolicy, Status, TreeBuilder,
    TreeBuilder as BehaviourTreeBuilder, TreeRuntime,
};
pub use blackboard::{Blackboard, Value};
pub use state::{MachineState, StateMachine, TransitionError, TransitionRecord};
pub use utility::{
    Combine, Consideration, Curve, UtilityOption, choose_best, choose_weighted, pick_best,
    pick_weighted, score_considerations, score_options,
};
