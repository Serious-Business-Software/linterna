//! Errors returned by the `netplay` crate.

use crate::PeerId;

/// Why a netplay operation failed.
#[derive(thiserror::Error, Debug, Clone, PartialEq, Eq)]
pub enum NetError {
    #[error("a match roster must assign at least one player slot")]
    EmptyRoster,
    #[error("a match roster accepts at most 4 player slots, got {requested}")]
    TooManySlots { requested: usize },
    #[error("match host {host:?} must own at least one player slot")]
    HostHasNoSlot { host: PeerId },
    #[error("peer id {peer:?} is reserved for relay groups")]
    ReservedPeerId { peer: PeerId },
    #[error("duplicate peer id {peer:?} in match roster")]
    DuplicatePeer { peer: PeerId },
    #[error("player slot {slot} is out of range (must be 0..4)")]
    InvalidSlot { slot: usize },
    #[error("owned player slot {slot} has no presence history")]
    MissingPresence { slot: usize },
    #[error("presence change for slot {slot} at tick {tick} precedes recorded tick {latest}")]
    OutOfOrderChange { slot: usize, tick: u32, latest: u32 },
    #[error("duplicate presence change for slot {slot} at tick {tick}")]
    DuplicateChangeTick { slot: usize, tick: u32 },
    #[error("player slot {slot} has no owner and cannot be present")]
    UnownedPresent { slot: usize },
    #[error("invalid netplay configuration: {0}")]
    Config(String),
    #[error("input for slot {slot} at tick {tick} exceeds allowed frontier {max}")]
    TooFarAhead { slot: usize, tick: u32, max: u32 },
    #[error("conflicting input for slot {slot} at tick {tick}")]
    Conflict { slot: usize, tick: u32 },
    #[error(
        "cannot roll back to tick {tick}: outside speculative window (oldest_in_ring={oldest_in_ring:?}, current={current})"
    )]
    RollbackOutOfWindow {
        tick: u32,
        oldest_in_ring: Option<u32>,
        current: u32,
    },
}
