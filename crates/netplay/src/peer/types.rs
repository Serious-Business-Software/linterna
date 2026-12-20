//! Protocol constants, peer roles, destinations, room member metadata, and status types (rules 2, 18, 28, 36).

use crate::{Group, PeerId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Interval between pre-start `Ping` datagrams in milliseconds (rule 21).
pub const HANDSHAKE_PING_INTERVAL_MS: u64 = 100;
/// Number of round-trip samples required per peer before sending `Ready` (rules 4, 18).
pub const READY_PING_SAMPLES: usize = 10;
/// Timeout in milliseconds before sending `Ready` with fallback RTTs (rule 18).
pub const READY_PING_TIMEOUT_MS: u64 = 3000;
/// Fallback RTT in milliseconds when no round trip was measured to a member (rule 18).
pub const READY_DEFAULT_RTT_MS: u32 = 300;
/// Maximum wait in milliseconds for members to send `Ready` before the host starts or aborts (rule 18).
pub const START_READY_TIMEOUT_MS: u64 = 10_000;
/// Number of recent RTT samples retained for the integer median (rule 21).
pub const RTT_WINDOW: usize = 16;
/// Keep-alive interval in milliseconds for `Inputs` datagrams during a match (rule 17).
pub const KEEPALIVE_INTERVAL_MS: u64 = 100;
/// Maximum `Inputs` datagrams sent per second per peer (rule 17).
pub const MAX_INPUT_DATAGRAMS_PER_SEC: usize = 60;
/// Maximum total datagrams sent per second per peer across all destinations (rule 17).
pub const MAX_DATAGRAMS_PER_SEC: usize = 200;
/// Maximum spectator-stream datagrams sent per second across all watchers (rules 17, 34).
pub const MAX_SPECTATOR_DATAGRAMS_PER_SEC: usize = 40;
/// Consecutive stalled ticks before `NetStatus` reports waiting for silent players (rule 6).
pub const STALL_WAITING_TICKS: u32 = 30;
/// Maximum dropped-and-counted hostile datagrams within [`HOSTILE_WINDOW_MS`] before silence (rule 36).
pub const HOSTILE_LIMIT: usize = 100;
/// Sliding window in milliseconds for counting hostile datagrams (rule 36).
pub const HOSTILE_WINDOW_MS: u64 = 10_000;
/// Maximum milliseconds to exchange `ReplayChunk` hashes after desync before leaving (rule 23).
pub const DESYNC_EXCHANGE_TIMEOUT_MS: u64 = 10_000;
/// Engine version advertised in `Hello` (rule 18; differences alone are accepted).
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Direct-link capabilities advertised by a room member (rule 28).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct LinkCaps(pub u8);

impl LinkCaps {
    /// Relay only (always available).
    pub const RELAY_ONLY: LinkCaps = LinkCaps(0);
    /// Direct browser WebRTC data channel (bit 0).
    pub const WEBRTC: LinkCaps = LinkCaps(1 << 0);
    /// Direct native LAN UDP socket (bit 1).
    pub const UDP_LAN: LinkCaps = LinkCaps(1 << 1);

    /// Bitwise union of two capability sets.
    pub const fn union(self, other: LinkCaps) -> LinkCaps {
        LinkCaps(self.0 | other.0)
    }

    /// Whether `self` and `other` share at least one direct link capability.
    pub const fn has_common_direct(self, other: LinkCaps) -> bool {
        (self.0 & other.0 & (Self::WEBRTC.0 | Self::UDP_LAN.0)) != 0
    }
}

/// A member listed in lobby room membership and `LobbyEvent::Starting` (rules 18, 28).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoomMember {
    pub peer: PeerId,
    pub name: String,
    /// Player slots wanted (`0` = spectator).
    pub slots: u8,
    pub links: LinkCaps,
}

/// Whether a peer currently owns player slots or watches the match (glossary, rules 16, 36).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Role {
    Player,
    Watcher,
}

/// Outgoing datagram destination yielded by [`crate::Peer::drain`] (rules 17, 28, 31).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dest {
    Peer(PeerId),
    Group(Group),
}

/// How a joining peer enters a match (rules 16, 18, 34).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinRole {
    Start,
    Spectate,
    Join { slots: u8, token: Option<u64> },
}

/// Terminal match outcome reported by [`crate::Peer::outcome`] (contract error behavior).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchEnd {
    Ended { reason: String },
    Left,
    Abandoned { reason: String },
    Desync { tick: u32, reason: String },
}

/// Actions [`crate::Peer::update`] asks its host to perform outside the sans-IO protocol.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Update {
    pub ticks_run: u32,
    pub reran: u32,
    pub slowed: bool,
    pub stalled: bool,
    pub remove_members: Vec<PeerId>,
    pub roles: Vec<(PeerId, Role)>,
    pub ended: Option<MatchEnd>,
}

/// Per-link status snapshot exposed in [`NetStatus`] (rules 19, 21, 36, 47).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeerLinkStatus {
    pub peer: PeerId,
    pub role: Role,
    pub connected: bool,
    pub rtt_ms: Option<u32>,
    pub advantage: i16,
    pub last_tick_heard: Option<u32>,
    /// The newest tick through which this peer has acknowledged every slot this member owns (`None` before its
    /// first ack). A runner leaving at the end waits for it so the other side is not starved of the last inputs.
    pub acked_tick: Option<u32>,
    pub waiting: bool,
    pub dropped: bool,
    pub silent: bool,
    pub hostile_dropped: u64,
}

/// Aggregate protocol status for overlays, records, and tests (rules 6, 15, 19, 47).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NetStatus {
    pub links: BTreeMap<PeerId, PeerLinkStatus>,
    pub input_delay: Option<u8>,
    pub waiting_for: Vec<PeerId>,
    pub seat: Option<(u8, u64)>,
    pub last_rollback_depth: u32,
    pub rerun_ticks_per_sec: u32,
    pub stalls: u64,
    pub lobby_lost: bool,
}
