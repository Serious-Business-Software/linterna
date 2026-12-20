#![forbid(unsafe_code)]
//! Native sockets for Linterna netplay: the development lobby and relay server of `docs/netplay-protocol.md`
//! (`devserver`, run by `linterna netplay-server`) and a WebSocket client for any provider's URL (`ws`).

pub mod devserver;
pub mod ws;

/// The largest WebSocket message and frame either side accepts (the protocol's 16 KiB text limit; relay frames are
/// far smaller).
pub const MAX_MESSAGE: usize = 16 * 1024;

/// 64-bit values straight from the operating system's random source, one draw each, for join codes, match ids and
/// seeds: a code a client sees says nothing about the next one.
pub fn os_random() -> Box<dyn FnMut() -> u64 + Send> {
    Box::new(|| getrandom::u64().expect("the operating system's random source failed"))
}

pub use devserver::DevServer;
pub use ws::{UrlLobby, WsSocket};
