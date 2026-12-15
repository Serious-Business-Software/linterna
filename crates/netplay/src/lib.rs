#![forbid(unsafe_code)]
//! Pure, I/O-free rollback netcode core for deterministic Linterna games.
//!
//! Implements the contract in `docs/superpowers/specs/2026-12-14-rollback-netcode-contract.md`: slot inputs,
//! deterministic merging and prediction, and match rosters, with integer arithmetic only.

pub mod conformance;
pub mod error;
pub mod fingerprint;
pub mod input;
pub mod merge;
pub mod roster;
pub mod script;
pub mod start;
pub mod timeline;

pub use error::NetError;
pub use fingerprint::{FINGERPRINT_TICKS, fingerprint};
pub use input::{SlotInput, local_slots};
pub use merge::{merge, predict};
pub use roster::{PeerId, Roster};
pub use script::InputScript;
pub use start::{DelayPolicy, Fingerprint, HostSetup, MatchStart};
pub use timeline::{Advance, TickEventsAt, Timeline, TimelineStats};
