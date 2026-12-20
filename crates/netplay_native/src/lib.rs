#![forbid(unsafe_code)]
//! Native sockets for Linterna netplay: the development lobby and relay server of `docs/netplay-protocol.md`
//! (`devserver`, run by `linterna netplay-server`) and a WebSocket client for any provider's URL (`ws`).

pub mod devserver;
pub mod ws;

/// The largest WebSocket message and frame either side accepts (the protocol's 16 KiB text limit; relay frames are
/// far smaller).
pub const MAX_MESSAGE: usize = 16 * 1024;

pub use devserver::DevServer;
pub use ws::{UrlLobby, WsSocket};
