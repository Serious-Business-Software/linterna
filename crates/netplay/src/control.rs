//! Reliable control messages, tag framing, binary bulk codecs, and rule 36 role table (rules 27, 27a, 36).

pub mod roles;

pub use roles::{AllowedSenders, CONTROL_ROLES, ControlError, ControlKind, SenderKind};

use crate::reliable::MAX_MESSAGE_BYTES;
use crate::{Fingerprint, MatchStart, PeerId, Roster, SlotInput};
use fixed::StateHash;
use game::launch::LaunchContext;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Every reliable control message defined in rule 27a's table.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum ControlMessage {
    Hello {
        protocol: u16,
        engine_version: String,
        game: String,
    },
    Welcome {
        config: serde_json::Value,
        seed: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        launch: Option<LaunchContext>,
        roster: Roster,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        start: Option<Box<MatchStart>>,
    },
    Ready {
        fingerprint: Fingerprint,
        rtt_ms: Vec<(PeerId, u32)>,
    },
    Refused {
        reason: String,
    },
    MatchStart(Box<MatchStart>),
    Seat {
        slots: u8,
        token: u64,
        roster: Roster,
    },
    Checksum {
        tick: u32,
        #[serde(with = "serde_hash")]
        hash: StateHash,
    },
    Desync {
        tick: u32,
        reason: String,
    },
    RecordDigest {
        blocks: Vec<(u32, u64)>,
    },
    DropSuspect {
        epoch: u32,
        peer: PeerId,
    },
    DropQuery {
        epoch: u32,
        query: u32,
        peers: Vec<PeerId>,
    },
    DropReply {
        epoch: u32,
        query: u32,
        held: Vec<(u8, Option<u32>)>,
    },
    DropAt {
        epoch: u32,
        slots: u8,
        ticks: Vec<(u8, u32)>,
    },
    InputRequest {
        slot: u8,
        from_tick: u32,
        to_tick: u32,
    },
    InputReply {
        slot: u8,
        first_tick: u32,
        inputs: Vec<SlotInput>,
    },
    Leave {
        frontier: Option<u32>,
    },
    Suspend,
    Resume,
    Ended {
        tick: Option<u32>,
        reason: String,
    },
    SpectateRequest {
        joining: u8,
    },
    SpectateAccept {
        confirmed_frontier: Option<u32>,
        history_bytes: u64,
        start: Box<MatchStart>,
    },
    HistoryRequest {
        from_tick: u32,
    },
    JoinRequest {
        slots: u8,
        token: Option<u64>,
    },
    JoinRefused {
        reason: String,
    },
    JoinAt {
        epoch: u32,
        slots: u8,
        peer: PeerId,
        tick: u32,
    },
}

impl ControlMessage {
    /// Returns the wire [`ControlKind`] for this message.
    pub fn kind(&self) -> ControlKind {
        match self {
            Self::Hello { .. } => ControlKind::Hello,
            Self::Welcome { .. } => ControlKind::Welcome,
            Self::Ready { .. } => ControlKind::Ready,
            Self::Refused { .. } => ControlKind::Refused,
            Self::MatchStart(_) => ControlKind::MatchStart,
            Self::Seat { .. } => ControlKind::Seat,
            Self::Checksum { .. } => ControlKind::Checksum,
            Self::Desync { .. } => ControlKind::Desync,
            Self::RecordDigest { .. } => ControlKind::RecordDigest,
            Self::DropSuspect { .. } => ControlKind::DropSuspect,
            Self::DropQuery { .. } => ControlKind::DropQuery,
            Self::DropReply { .. } => ControlKind::DropReply,
            Self::DropAt { .. } => ControlKind::DropAt,
            Self::InputRequest { .. } => ControlKind::InputRequest,
            Self::InputReply { .. } => ControlKind::InputReply,
            Self::Leave { .. } => ControlKind::Leave,
            Self::Suspend => ControlKind::Suspend,
            Self::Resume => ControlKind::Resume,
            Self::Ended { .. } => ControlKind::Ended,
            Self::SpectateRequest { .. } => ControlKind::SpectateRequest,
            Self::SpectateAccept { .. } => ControlKind::SpectateAccept,
            Self::HistoryRequest { .. } => ControlKind::HistoryRequest,
            Self::JoinRequest { .. } => ControlKind::JoinRequest,
            Self::JoinRefused { .. } => ControlKind::JoinRefused,
            Self::JoinAt { .. } => ControlKind::JoinAt,
        }
    }
}

/// Encodes `msg` as a 1-byte [`ControlKind`] tag followed by its JSON or binary body (rule 27).
pub fn encode_control(msg: &ControlMessage) -> Result<Vec<u8>, ControlError> {
    validate_control(msg)?;
    let mut out = vec![msg.kind() as u8];
    serde_json::to_writer(&mut out, msg).map_err(|e| ControlError::Json(e.to_string()))?;
    if out.len() > MAX_MESSAGE_BYTES {
        return Err(ControlError::TooLarge {
            len: out.len(),
            max: MAX_MESSAGE_BYTES,
        });
    }
    Ok(out)
}

/// Decodes a tagged reliable control message, enforcing bounds, `deny_unknown_fields`, and field invariants.
pub fn decode_control(bytes: &[u8]) -> Result<ControlMessage, ControlError> {
    if bytes.is_empty() {
        return Err(ControlError::Empty);
    }
    if bytes.len() > MAX_MESSAGE_BYTES {
        return Err(ControlError::TooLarge {
            len: bytes.len(),
            max: MAX_MESSAGE_BYTES,
        });
    }
    let kind = ControlKind::from_tag(bytes[0])?;
    let msg: ControlMessage =
        serde_json::from_slice(&bytes[1..]).map_err(|e| ControlError::Json(e.to_string()))?;
    if msg.kind() != kind {
        return Err(ControlError::TagMismatch {
            tag: kind,
            body: msg.kind(),
        });
    }
    validate_control(&msg)?;
    Ok(msg)
}

fn validate_control(msg: &ControlMessage) -> Result<(), ControlError> {
    match msg {
        ControlMessage::Ready { rtt_ms, .. } if rtt_ms.iter().any(|(p, _)| p.is_reserved()) => {
            Err(ControlError::Invalid("reserved PeerId in Ready"))
        }
        ControlMessage::Seat { slots, .. } if slots & !0b1111 != 0 => {
            Err(ControlError::Invalid("Seat slots outside 0..4"))
        }
        ControlMessage::DropSuspect { peer, .. } if peer.is_reserved() => {
            Err(ControlError::Invalid("reserved PeerId in DropSuspect"))
        }
        ControlMessage::DropQuery { peers, .. } if peers.iter().any(|p| p.is_reserved()) => {
            Err(ControlError::Invalid("reserved PeerId in DropQuery"))
        }
        ControlMessage::DropReply { held, .. } if held.iter().any(|&(s, _)| s >= 4) => {
            Err(ControlError::Invalid("slot outside 0..4 in DropReply"))
        }
        ControlMessage::DropAt { slots, ticks, .. }
            if (slots & !0b1111 != 0) || ticks.iter().any(|&(s, _)| s >= 4) =>
        {
            Err(ControlError::Invalid("slot outside 0..4 in DropAt"))
        }
        ControlMessage::InputRequest {
            slot,
            from_tick,
            to_tick,
        } if *slot >= 4 || from_tick > to_tick => {
            Err(ControlError::Invalid("invalid InputRequest range or slot"))
        }
        ControlMessage::InputReply { slot, inputs, .. }
            if *slot >= 4 || inputs.iter().any(|i| *i != i.clamped()) =>
        {
            Err(ControlError::Invalid(
                "invalid slot or uncanonical InputReply",
            ))
        }
        ControlMessage::JoinAt { slots, peer, .. }
            if (slots & !0b1111 != 0) || peer.is_reserved() =>
        {
            Err(ControlError::Invalid("invalid JoinAt slots or peer"))
        }
        _ => Ok(()),
    }
}

mod serde_hash {
    use super::*;

    pub(super) fn serialize<S: Serializer>(h: &StateHash, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&h.to_hex())
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<StateHash, D::Error> {
        let hex = String::deserialize(d)?;
        StateHash::from_hex(&hex)
            .ok_or_else(|| serde::de::Error::custom("StateHash must be 16 hex digits"))
    }
}
