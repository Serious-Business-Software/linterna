//! A store over HTTP for games sold as a direct download, for any server that speaks `docs/store-protocol.md`. This
//! is the part that decides which server may be talked to: [`HttpStoreConfig`].

#![forbid(unsafe_code)]

mod address;
mod config;

pub use config::{HttpStoreConfig, TIMEOUT};
