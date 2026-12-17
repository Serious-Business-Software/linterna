//! Reliable control messages, tag framing, binary bulk codecs, and rule 36 role table (rules 27, 27a, 36).

pub mod binary;
pub mod roles;
mod validate;

pub use binary::{MAX_HISTORY_CHUNK_TICKS, MAX_REPLAY_CHUNK_HASHES};
pub use roles::{AllowedSenders, CONTROL_ROLES, ControlError, ControlKind, SenderKind};
use validate::validate_control;

/// Maximum slot inputs carried in one `InputReply` (rule 15, rule 36).
pub const MAX_INPUT_REPLY_TICKS: usize = 4096;
/// Maximum aligned block digests carried in one `RecordDigest` (rule 22, rule 36).
pub const MAX_RECORD_DIGEST_BLOCKS: usize = 65_536;

const CAP_SENTINEL: &str = "netplay_cap_exceeded";

fn max_json_body_bytes(kind: ControlKind) -> usize {
    match kind {
        ControlKind::Welcome | ControlKind::MatchStart | ControlKind::SpectateAccept => {
            MAX_MESSAGE_BYTES
        }
        ControlKind::RecordDigest => 3 * 1024 * 1024,
        ControlKind::InputReply => 2 * 1024 * 1024,
        ControlKind::Seat => 128 * 1024,
        ControlKind::Refused
        | ControlKind::Desync
        | ControlKind::Ended
        | ControlKind::JoinRefused => 4096,
        ControlKind::Hello => 1024,
        _ => 512,
    }
}

use crate::reliable::MAX_MESSAGE_BYTES;
use crate::{Fingerprint, MatchStart, PeerId, Roster, SlotInput};
use fixed::StateHash;
use game::Inputs;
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
        #[serde(deserialize_with = "de_vec_4")]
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
    #[serde(skip)]
    ReplayChunk {
        start_tick: u32,
        hashes: Vec<StateHash>,
    },
    RecordDigest {
        #[serde(deserialize_with = "de_vec_digest")]
        blocks: Vec<(u32, u64)>,
    },
    DropSuspect {
        epoch: u32,
        peer: PeerId,
    },
    DropQuery {
        epoch: u32,
        query: u32,
        #[serde(deserialize_with = "de_vec_4")]
        peers: Vec<PeerId>,
    },
    DropReply {
        epoch: u32,
        query: u32,
        #[serde(deserialize_with = "de_vec_4")]
        held: Vec<(u8, Option<u32>)>,
    },
    DropAt {
        epoch: u32,
        slots: u8,
        #[serde(deserialize_with = "de_vec_4")]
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
        #[serde(deserialize_with = "de_vec_inputs")]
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
    #[serde(skip)]
    HistoryChunk {
        first_tick: u32,
        inputs: Vec<Inputs>,
        checksums: Vec<(u32, StateHash)>,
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
    #[serde(skip)]
    StateChunk {
        tick: u32,
        total_bytes: u32,
        offset: u32,
        data: Vec<u8>,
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
            Self::ReplayChunk { .. } => ControlKind::ReplayChunk,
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
            Self::HistoryChunk { .. } => ControlKind::HistoryChunk,
            Self::JoinRequest { .. } => ControlKind::JoinRequest,
            Self::JoinRefused { .. } => ControlKind::JoinRefused,
            Self::JoinAt { .. } => ControlKind::JoinAt,
            Self::StateChunk { .. } => ControlKind::StateChunk,
        }
    }
}

/// Encodes `msg` as a 1-byte [`ControlKind`] tag followed by its JSON or binary body (rule 27).
pub fn encode_control(msg: &ControlMessage) -> Result<Vec<u8>, ControlError> {
    validate_control(msg)?;
    let mut out = vec![msg.kind() as u8];
    match msg {
        ControlMessage::ReplayChunk { start_tick, hashes } => {
            binary::encode_replay_chunk(*start_tick, hashes, &mut out)?;
        }
        ControlMessage::HistoryChunk {
            first_tick,
            inputs,
            checksums,
        } => {
            binary::encode_history_chunk(*first_tick, inputs, checksums, &mut out)?;
        }
        ControlMessage::StateChunk {
            tick,
            total_bytes,
            offset,
            data,
        } => {
            binary::encode_state_chunk(*tick, *total_bytes, *offset, data, &mut out)?;
        }
        _ => {
            serde_json::to_writer(&mut out, msg).map_err(|e| ControlError::Json(e.to_string()))?;
            let body_len = out.len().saturating_sub(1);
            let body_cap = max_json_body_bytes(msg.kind());
            if body_len > body_cap {
                return Err(ControlError::TooLarge {
                    len: body_len,
                    max: body_cap,
                });
            }
        }
    }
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
    let body = &bytes[1..];
    match kind {
        ControlKind::ReplayChunk => return binary::decode_replay_chunk(body),
        ControlKind::HistoryChunk => return binary::decode_history_chunk(body),
        ControlKind::StateChunk => return binary::decode_state_chunk(body),
        _ => {}
    }
    let body_cap = max_json_body_bytes(kind);
    if body.len() > body_cap {
        return Err(ControlError::TooLarge {
            len: body.len(),
            max: body_cap,
        });
    }
    let msg: ControlMessage = serde_json::from_slice(body).map_err(|e| {
        let s = e.to_string();
        if s.contains(CAP_SENTINEL) {
            ControlError::Invalid("control message vector exceeds protocol bound")
        } else {
            ControlError::Json(s)
        }
    })?;
    if msg.kind() != kind {
        return Err(ControlError::TagMismatch {
            tag: kind,
            body: msg.kind(),
        });
    }
    validate_control(&msg)?;
    Ok(msg)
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

fn de_bounded_vec<'de, D, T, const MAX: usize>(d: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct Visitor<T, const MAX: usize>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>, const MAX: usize> serde::de::Visitor<'de> for Visitor<T, MAX> {
        type Value = Vec<T>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "a sequence of at most {MAX} elements")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> Result<Self::Value, A::Error> {
            let cap = seq.size_hint().unwrap_or(0).min(MAX);
            let mut out = Vec::with_capacity(cap);
            while let Some(item) = seq.next_element()? {
                if out.len() >= MAX {
                    return Err(serde::de::Error::custom(CAP_SENTINEL));
                }
                out.push(item);
            }
            Ok(out)
        }
    }
    d.deserialize_seq(Visitor::<T, MAX>(std::marker::PhantomData))
}

fn de_vec_4<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Vec<T>, D::Error> {
    de_bounded_vec::<D, T, 4>(d)
}

fn de_vec_inputs<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<SlotInput>, D::Error> {
    de_bounded_vec::<D, SlotInput, MAX_INPUT_REPLY_TICKS>(d)
}

fn de_vec_digest<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<(u32, u64)>, D::Error> {
    de_bounded_vec::<D, (u32, u64), MAX_RECORD_DIGEST_BLOCKS>(d)
}
