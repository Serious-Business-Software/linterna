//! Control message tag table and rule 36 sender-role table (rules 27, 27a, 36).

use crate::wire::WireError;

/// Errors returned when encoding or decoding reliable control messages.
#[derive(thiserror::Error, Debug, Clone, PartialEq, Eq)]
pub enum ControlError {
    #[error("control message is empty")]
    Empty,
    #[error("control message length {len} exceeds maximum {max} bytes")]
    TooLarge { len: usize, max: usize },
    #[error("unknown control message tag {tag}")]
    UnknownTag { tag: u8 },
    #[error("control message tag {tag:?} does not match decoded body {body:?}")]
    TagMismatch { tag: ControlKind, body: ControlKind },
    #[error("invalid control message JSON: {0}")]
    Json(String),
    #[error("invalid binary control body: {0}")]
    Wire(#[from] WireError),
    #[error("invalid control message field: {0}")]
    Invalid(&'static str),
}

/// Tag byte identifying each of the 28 reliable control message kinds (rules 27, 27a).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum ControlKind {
    Hello = 1,
    Welcome = 2,
    Ready = 3,
    Refused = 4,
    MatchStart = 5,
    Seat = 6,
    Checksum = 7,
    Desync = 8,
    ReplayChunk = 9,
    RecordDigest = 10,
    DropSuspect = 11,
    DropQuery = 12,
    DropReply = 13,
    DropAt = 14,
    InputRequest = 15,
    InputReply = 16,
    Leave = 17,
    Suspend = 18,
    Resume = 19,
    Ended = 20,
    SpectateRequest = 21,
    SpectateAccept = 22,
    HistoryRequest = 23,
    HistoryChunk = 24,
    JoinRequest = 25,
    JoinRefused = 26,
    JoinAt = 27,
    StateChunk = 28,
}

/// Sender classification used by rule 36's role table (separate from RN-11's `Role`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SenderKind {
    /// The match host (which always owns at least one slot).
    Host,
    /// A current non-host slot owner (member).
    SlotOwner,
    /// A slot owner currently leaving (may still answer host `InputRequest`, rule 36).
    LeavingSlotOwner,
    /// A spectator or a joiner before its join tick (owns no slot).
    Watcher,
}

/// Rule 36 sender-role policy for one reliable control message kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AllowedSenders {
    /// Only the match host.
    HostOnly,
    /// Any peer of the match (member or watcher).
    AnyPeer,
    /// The match host or a current member (`InputRequest`).
    HostOrMember,
    /// Only a current slot owner (including the match host).
    SlotOwnerOnly,
    /// The match host to members, or a current/leaving slot owner to the host (`InputReply`, rules 17 & 36).
    HostOrReplyingOwner,
}

impl AllowedSenders {
    /// Whether `sender` is permitted to send a message with this policy to a receiver whose host status is `receiver_is_host`.
    pub const fn permits(self, sender: SenderKind, receiver_is_host: bool) -> bool {
        match self {
            Self::HostOnly => matches!(sender, SenderKind::Host),
            Self::AnyPeer => true,
            Self::HostOrMember => matches!(sender, SenderKind::Host | SenderKind::SlotOwner),
            Self::SlotOwnerOnly => matches!(sender, SenderKind::Host | SenderKind::SlotOwner),
            Self::HostOrReplyingOwner => match sender {
                SenderKind::Host => true,
                SenderKind::SlotOwner | SenderKind::LeavingSlotOwner => receiver_is_host,
                SenderKind::Watcher => false,
            },
        }
    }
}

/// Authoritative rule 36 role table for all 28 reliable control message kinds.
pub const CONTROL_ROLES: [(ControlKind, AllowedSenders); 28] = [
    (ControlKind::Hello, AllowedSenders::AnyPeer),
    (ControlKind::Welcome, AllowedSenders::HostOnly),
    (ControlKind::Ready, AllowedSenders::AnyPeer),
    (ControlKind::Refused, AllowedSenders::HostOnly),
    (ControlKind::MatchStart, AllowedSenders::HostOnly),
    (ControlKind::Seat, AllowedSenders::HostOnly),
    (ControlKind::Checksum, AllowedSenders::SlotOwnerOnly),
    (ControlKind::Desync, AllowedSenders::SlotOwnerOnly),
    (ControlKind::ReplayChunk, AllowedSenders::SlotOwnerOnly),
    (ControlKind::RecordDigest, AllowedSenders::SlotOwnerOnly),
    (ControlKind::DropSuspect, AllowedSenders::SlotOwnerOnly),
    (ControlKind::DropQuery, AllowedSenders::HostOnly),
    (ControlKind::DropReply, AllowedSenders::SlotOwnerOnly),
    (ControlKind::DropAt, AllowedSenders::HostOnly),
    (ControlKind::InputRequest, AllowedSenders::HostOrMember),
    (ControlKind::InputReply, AllowedSenders::HostOrReplyingOwner),
    (ControlKind::Leave, AllowedSenders::AnyPeer),
    (ControlKind::Suspend, AllowedSenders::AnyPeer),
    (ControlKind::Resume, AllowedSenders::AnyPeer),
    (ControlKind::Ended, AllowedSenders::HostOnly),
    (ControlKind::SpectateRequest, AllowedSenders::AnyPeer),
    (ControlKind::SpectateAccept, AllowedSenders::HostOnly),
    (ControlKind::HistoryRequest, AllowedSenders::AnyPeer),
    (ControlKind::HistoryChunk, AllowedSenders::HostOnly),
    (ControlKind::JoinRequest, AllowedSenders::AnyPeer),
    (ControlKind::JoinRefused, AllowedSenders::HostOnly),
    (ControlKind::JoinAt, AllowedSenders::HostOnly),
    (ControlKind::StateChunk, AllowedSenders::HostOnly),
];

impl ControlKind {
    /// All 28 reliable control message kinds in tag order (rule 27a).
    pub const ALL: [ControlKind; 28] = [
        Self::Hello,
        Self::Welcome,
        Self::Ready,
        Self::Refused,
        Self::MatchStart,
        Self::Seat,
        Self::Checksum,
        Self::Desync,
        Self::ReplayChunk,
        Self::RecordDigest,
        Self::DropSuspect,
        Self::DropQuery,
        Self::DropReply,
        Self::DropAt,
        Self::InputRequest,
        Self::InputReply,
        Self::Leave,
        Self::Suspend,
        Self::Resume,
        Self::Ended,
        Self::SpectateRequest,
        Self::SpectateAccept,
        Self::HistoryRequest,
        Self::HistoryChunk,
        Self::JoinRequest,
        Self::JoinRefused,
        Self::JoinAt,
        Self::StateChunk,
    ];

    /// Parses a wire tag byte into a [`ControlKind`].
    pub fn from_tag(tag: u8) -> Result<Self, ControlError> {
        Self::ALL
            .get(usize::from(tag).wrapping_sub(1))
            .copied()
            .ok_or(ControlError::UnknownTag { tag })
    }

    /// Rule 36 sender-role policy for this control message kind.
    pub const fn allowed_senders(self) -> AllowedSenders {
        CONTROL_ROLES[(self as usize) - 1].1
    }

    /// Whether this kind carries a binary body rather than JSON (rule 27).
    pub const fn is_binary(self) -> bool {
        matches!(
            self,
            Self::ReplayChunk | Self::HistoryChunk | Self::StateChunk
        )
    }
}
