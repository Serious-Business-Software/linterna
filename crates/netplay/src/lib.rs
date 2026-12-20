#![forbid(unsafe_code)]
//! Pure, I/O-free rollback netcode core for deterministic Linterna games.
//!
//! Implements the contract in `docs/superpowers/specs/2026-12-14-rollback-netcode-contract.md`: slot inputs,
//! deterministic merging and prediction, match rosters and start configuration, the rollback timeline, seeded input
//! scripts, rules fingerprints, the sync test and conformance test games, with integer arithmetic only.

pub mod clock;
pub mod conformance;
pub mod control;
pub mod desync;
pub mod error;
pub mod fingerprint;
pub mod input;
pub mod links;
pub mod lobby;
pub mod merge;
pub mod online;
pub mod peer;
pub mod reliable;
pub mod roster;
pub mod script;
pub mod sim;
pub mod start;
pub mod sync_test;
pub mod timeline;
pub mod transport;
pub mod wire;

pub use desync::DesyncReport;
pub use error::NetError;
pub use fingerprint::{FINGERPRINT_TICKS, fingerprint};
pub use input::{SlotInput, local_slots};
pub use links::{LinkVia, Links};
pub use merge::{merge, predict};
pub use peer::{
    Dest, JoinRole, LinkCaps, MatchEnd, NetStatus, Peer, PeerLinkStatus, Role, RoomMember, Update,
};
pub use roster::{PeerId, Roster};
pub use script::InputScript;
pub use start::{DelayPolicy, Fingerprint, HostSetup, MatchStart};
pub use sync_test::{SyncDetail, SyncFailure, sync_test, sync_test_detailed};
pub use timeline::{Advance, TickEventsAt, Timeline, TimelineStats};
pub use transport::{Group, LinkEvent, Loopback, Transport};
