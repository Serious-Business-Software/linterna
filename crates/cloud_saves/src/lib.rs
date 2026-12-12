//! Cloud saves for any provider. A [`CloudBackend`] stores one player's save slots somewhere else (a server, a
//! folder, a platform's cloud); the engine owns the trait, the sync and its conflict rule, so a provider is only an
//! adapter. Nothing here talks to a network: adapters that do are their own crates.
//!
//! Backends compare nothing themselves. Sync decides by each save's content hash (the checksum that ends every
//! save), and uses a [`Version`] only to make a write conditional: a write names the state it expects the slot to
//! be in, and a backend with conditional writes refuses it as a [`CloudError::Conflict`] when the slot moved on.

#![forbid(unsafe_code)]

pub mod conformance;
mod content;
mod folder;
mod memory;
mod pace;
mod record;
mod sync;

pub use content::{Content, TOMBSTONE_FORMAT, save_meta, tombstone, verify};
pub use folder::{FolderBackend, STALE_LOCK};
pub use memory::MemoryBackend;
pub use pace::{MAX_BACKOFF_MS, PacedSync, Pacer, SYNC_GAP_MS, report_lines};
pub use record::{RECORD_SLOT, SyncRecord, Synced};
pub use sync::{MAX_COPIES, SyncBusy, SyncReport, sync, try_sync};

use serde::{Deserialize, Serialize};

/// A backend's name for one stored version of a slot. Opaque: only compared for equality, and never reused for
/// another write of the same slot.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Version(pub String);

/// The state an upload expects the slot to be in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expect {
    /// Nothing is stored in the slot, not even a tombstone.
    Absent,
    /// The slot holds this version.
    Version(Version),
}

/// What sync needs to know about a stored slot without downloading it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotMeta {
    /// The save's checksum (the 16 hex digits that end it), or the tombstone's.
    pub content_hash: String,
    /// When the save was made, in milliseconds since the Unix epoch, by the saving device's clock.
    pub saved_at_ms: u64,
    /// The tick the save was made at; 0 for a tombstone.
    pub tick: u32,
    /// The stored document's length in bytes.
    pub size: u64,
    /// The slot was deleted: the document is a tombstone, which a backend may leave out of its slot limit.
    pub tombstone: bool,
}

/// A slot as a backend stores it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteSlot {
    pub slot: String,
    pub version: Version,
    pub meta: SlotMeta,
}

/// What a backend can promise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capabilities {
    /// Uploads and removes honour their [`Expect`]. Without this, sync never replaces a local save without
    /// keeping a conflict copy first.
    pub conditional_writes: bool,
    /// The largest document it stores, if it has a limit.
    pub max_bytes: Option<u64>,
    /// The most live (not deleted) slots per game, if it has a limit.
    pub max_slots: Option<u32>,
}

/// Why a backend call failed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CloudError {
    /// The slot is not in the state the call expected; `current` is what it holds now.
    #[error("the cloud slot changed since it was last read")]
    Conflict { current: Option<RemoteSlot> },
    /// The backend refused the credentials, or there are none; the player needs to sign in or link again.
    #[error("not signed in to the cloud")]
    Unauthorized,
    #[error("the save is larger than the cloud allows ({max} bytes)")]
    TooLarge { max: u64 },
    #[error("the cloud holds as many saves as it allows")]
    SlotLimit,
    /// Try again later: offline, rate limited, or the service is down. Nothing changed.
    #[error("the cloud is unavailable: {0}")]
    Unavailable(String),
    #[error("cloud error: {0}")]
    Other(String),
}

/// One player's saves somewhere else. Calls block, so they run off the frame thread; an adapter over an async SDK
/// blocks inside itself. Signing in or linking a device is the adapter's business, before it is handed to sync.
pub trait CloudBackend: Send {
    /// The account and place (such as `memory:3` or `folder:/path`), never a secret, so a sync record made
    /// against one backend is never applied to another.
    fn id(&self) -> String;
    fn capabilities(&self) -> Capabilities;
    /// Every slot stored for `game`, tombstones included, in any order.
    fn list(&mut self, game: &str) -> Result<Vec<RemoteSlot>, CloudError>;
    /// The slot and its exact bytes, or `None` if nothing is stored.
    fn download(
        &mut self,
        game: &str,
        slot: &str,
    ) -> Result<Option<(RemoteSlot, Vec<u8>)>, CloudError>;
    /// Stores `bytes` as the slot's new version, only if the slot is in the state `expect` names; otherwise
    /// `Conflict` with what it holds.
    fn upload(
        &mut self,
        game: &str,
        slot: &str,
        bytes: &[u8],
        meta: &SlotMeta,
        expect: &Expect,
    ) -> Result<RemoteSlot, CloudError>;
    /// Removes a tombstone, only if the slot still holds version `expect`; it never removes a live save (sync
    /// deletes a save by uploading a tombstone). For cleaning up old tombstones.
    fn remove(&mut self, game: &str, slot: &str, expect: &Version) -> Result<(), CloudError>;
}
