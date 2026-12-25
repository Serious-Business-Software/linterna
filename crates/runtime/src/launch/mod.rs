//! The host side of launch contexts (E4): where a game's profile is kept, and (in later steps) the clock, the seeds
//! and the one type every host steps its session through. See
//! `docs/superpowers/specs/2026-12-12-launch-context-contract.md`.

pub mod conformance;
mod device;
mod driver;
mod live;
mod store;

pub use device::{DeviceClock, window_driver};
pub use driver::{
    HostClock, LaunchDriver, MAX_PROFILE_BYTES, ScriptedClock, SeedPolicy, SlotLister,
};
pub use live::{LiveEdit, LiveSession, NoRerun, NoTools, RERUN_MAX_TICKS, RERUN_SLICE};
pub use store::{MAX_ASIDES, MemoryProfile, ProfileStore, SlotProfile, profile_slot};
