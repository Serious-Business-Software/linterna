//! The lobby and relay of `docs/netplay-protocol.md` (rules 29 to 32): frames, the reference room server, the
//! provider-agnostic client seam and the relay `Transport`.

pub mod client;
pub mod frames;
pub mod memory;
pub mod relay;
pub mod rooms;

pub use client::{LobbyProvider, LobbySocket, RoomConnection, RoomEvent, RoomTarget, SocketEvent};
pub use memory::MemoryRelay;
pub use relay::RelayTransport;
