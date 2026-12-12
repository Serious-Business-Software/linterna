//! The host side of launch contexts (E4): where a game's profile is kept, and (in later steps) the clock, the seeds
//! and the one type every host steps its session through. See
//! `docs/superpowers/specs/2026-12-12-launch-context-contract.md`.

mod store;

pub use store::{MemoryProfile, ProfileStore, SlotProfile, profile_slot};
