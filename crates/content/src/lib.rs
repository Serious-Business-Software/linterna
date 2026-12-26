#![forbid(unsafe_code)]
#![no_std]
//! Runtime content: content packs loaded from folders or `.lpak` files, the ordered content set a session runs with,
//! and the manifest replays and saves record (contract `docs/superpowers/specs/2026-12-20-mods-runtime-content-contract.md`).

#[macro_use]
extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

pub mod error;
#[cfg(all(feature = "std", not(target_arch = "wasm32")))]
mod folder;
pub mod hash;
pub mod library;
pub mod limits;
pub mod lpak;
pub mod manifest;
#[doc(hidden)]
pub mod once;
pub mod pack;
pub mod path;
mod prelude;
pub mod set;

pub use error::ContentError;
pub use hash::PackHash;
pub use library::{ContentLibrary, Mismatch, compare};
pub use limits::Limits;
pub use manifest::{ModEntry, PACK_FORMAT, PackManifest, pack_schema};
pub use pack::Pack;
pub use path::LogicalPath;
pub use set::{ContentManifest, ContentRef, ContentSet, MODS_RUNTIME};
