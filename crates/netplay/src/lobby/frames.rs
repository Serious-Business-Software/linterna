//! Lobby and relay frames of `docs/netplay-protocol.md` (rules 29 to 31, 36): JSON control frames, binary relay
//! framing and join codes.

use crate::PeerId;
use crate::peer::{LinkCaps, RoomMember};
use crate::wire::{MAX_DATAGRAM, WireError};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// The protocol version a `hello` names.
pub const RELAY_PROTOCOL: u16 = 1;
/// Largest text frame either side accepts.
pub const MAX_TEXT_FRAME: usize = 16 * 1024;
/// Largest binary relay frame: a 2-byte address and one datagram.
pub const MAX_RELAY_FRAME: usize = 2 + MAX_DATAGRAM;
/// The 31 characters a join code is drawn from (rule 30).
pub const CODE_ALPHABET: &[u8; 31] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
/// Characters in a join code.
pub const CODE_LEN: usize = 6;
/// Most player slots a room holds.
pub const MAX_ROOM_SLOTS: u8 = 4;
/// Longest display name in characters.
pub const MAX_NAME_CHARS: usize = 24;
/// Longest game name in bytes.
pub const MAX_GAME_BYTES: usize = 32;

/// A frame a client sends.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClientFrame {
    Hello {
        protocol: u16,
        game: String,
        name: String,
        slots: u8,
        /// The game's most player slots; the room keeps its creator's value and refuses joins past it.
        max_slots: u8,
        links: LinkCaps,
    },
    Start {
        #[serde(with = "u64_string")]
        match_id: u64,
    },
}

/// A frame the server sends.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ServerFrame {
    Joined {
        me: PeerId,
        host: PeerId,
        code: String,
        members: Vec<RoomMember>,
        #[serde(with = "opt_u64_string")]
        match_id: Option<u64>,
    },
    MemberJoined {
        member: RoomMember,
    },
    MemberLeft {
        peer: PeerId,
    },
    Starting {
        #[serde(with = "u64_string")]
        match_id: u64,
        members: Vec<RoomMember>,
    },
    Error {
        reason: String,
        fatal: bool,
    },
}

/// Why a text frame was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrameError {
    TooLong(usize),
    Malformed(String),
}

/// Parses a client frame, refusing frames over [`MAX_TEXT_FRAME`] before reading them (rule 36).
pub fn parse_client(text: &str) -> Result<ClientFrame, FrameError> {
    parse(text)
}

/// Parses a server frame, refusing frames over [`MAX_TEXT_FRAME`] before reading them (rule 36).
pub fn parse_server(text: &str) -> Result<ServerFrame, FrameError> {
    parse(text)
}

fn parse<T: for<'de> Deserialize<'de>>(text: &str) -> Result<T, FrameError> {
    if text.len() > MAX_TEXT_FRAME {
        return Err(FrameError::TooLong(text.len()));
    }
    serde_json::from_str(text).map_err(|e| FrameError::Malformed(e.to_string()))
}

/// Serializes a frame as one JSON line.
pub fn to_text<T: Serialize>(frame: &T) -> String {
    serde_json::to_string(frame).unwrap_or_default()
}

/// A binary relay frame: `addr` (a destination from a client, a sender from the server) then the datagram.
pub fn encode_relay(addr: u16, datagram: &[u8]) -> Result<Vec<u8>, WireError> {
    if datagram.is_empty() {
        let (offset, needed, remaining) = (0, 1, 0);
        return Err(WireError::Truncated {
            offset,
            needed,
            remaining,
        });
    }
    if datagram.len() > MAX_DATAGRAM {
        return Err(WireError::Oversize {
            len: datagram.len(),
            max: MAX_DATAGRAM,
        });
    }
    let mut out = Vec::with_capacity(2 + datagram.len());
    out.extend_from_slice(&addr.to_le_bytes());
    out.extend_from_slice(datagram);
    Ok(out)
}

/// Splits a binary relay frame into its address and datagram; refuses frames under 3 or over
/// [`MAX_RELAY_FRAME`] bytes.
pub fn decode_relay(frame: &[u8]) -> Result<(u16, &[u8]), WireError> {
    if frame.len() < 3 {
        return Err(WireError::Truncated {
            offset: 0,
            needed: 3,
            remaining: frame.len(),
        });
    }
    if frame.len() > MAX_RELAY_FRAME {
        return Err(WireError::Oversize {
            len: frame.len(),
            max: MAX_RELAY_FRAME,
        });
    }
    Ok((u16::from_le_bytes([frame[0], frame[1]]), &frame[2..]))
}

/// A typed code as the protocol compares it: ASCII letters uppercased, spaces and dashes removed; `None` unless the
/// result is [`CODE_LEN`] characters of [`CODE_ALPHABET`].
pub fn normalize_code(typed: &str) -> Option<String> {
    let code: String = typed
        .chars()
        .filter(|c| *c != ' ' && *c != '-')
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let ok = code.len() == CODE_LEN && code.bytes().all(|b| CODE_ALPHABET.contains(&b));
    ok.then_some(code)
}

/// A join code drawn from a 64-bit random value (base 31, least significant character first).
pub fn code_from_random(mut value: u64) -> String {
    let mut code = String::with_capacity(CODE_LEN);
    for _ in 0..CODE_LEN {
        code.push(char::from(CODE_ALPHABET[(value % 31) as usize]));
        value /= 31;
    }
    code
}

/// Whether a `hello`'s fields are in range (`docs/netplay-protocol.md`): `Err` names the refusal reason.
pub fn check_hello(
    protocol: u16,
    game: &str,
    name: &str,
    (slots, max_slots): (u8, u8),
) -> Result<(), &'static str> {
    if protocol != RELAY_PROTOCOL {
        return Err("protocol");
    }
    if slots == 0 {
        return Err("spectators_unsupported");
    }
    let game_ok = !game.is_empty()
        && game.len() <= MAX_GAME_BYTES
        && game
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-');
    if !game_ok || !name_ok(name) || slots > max_slots || max_slots > MAX_ROOM_SLOTS {
        return Err("bad_hello");
    }
    Ok(())
}

/// A display name: 1 to [`MAX_NAME_CHARS`] scalar values, none of general category Cc (U+0000 to U+001F and U+007F to
/// U+009F, which is what `char::is_control` tests).
pub fn name_ok(name: &str) -> bool {
    let chars = name.chars().count();
    (1..=MAX_NAME_CHARS).contains(&chars) && !name.chars().any(char::is_control)
}

/// A member a server may announce: a real id (not 0, not a group), 1 to 4 slots and a valid name.
pub fn member_ok(m: &RoomMember) -> bool {
    m.peer.0 != 0
        && !m.peer.is_reserved()
        && (1..=MAX_ROOM_SLOTS).contains(&m.slots)
        && name_ok(&m.name)
}

/// A roster a server may announce: valid members, no id twice, at most [`MAX_ROOM_SLOTS`] slots in all.
pub fn roster_ok(members: &[RoomMember]) -> bool {
    let ids: std::collections::BTreeSet<PeerId> = members.iter().map(|m| m.peer).collect();
    ids.len() == members.len()
        && members.iter().all(member_ok)
        && members.iter().map(|m| usize::from(m.slots)).sum::<usize>()
            <= usize::from(MAX_ROOM_SLOTS)
}

mod u64_string {
    use super::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &u64, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&v.to_string())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
        parse_canonical(&String::deserialize(d)?).map_err(serde::de::Error::custom)
    }

    /// A decimal string of 1 to 20 digits without leading zeros, at most `u64::MAX`.
    pub fn parse_canonical(text: &str) -> Result<u64, &'static str> {
        let digits = text.bytes().all(|b| b.is_ascii_digit());
        let leading_zero = text.len() > 1 && text.starts_with('0');
        if text.is_empty() || text.len() > 20 || !digits || leading_zero {
            return Err("match_id must be a canonical decimal string");
        }
        text.parse().map_err(|_| "match_id is larger than 2^64 - 1")
    }
}

mod opt_u64_string {
    use super::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(v: &Option<u64>, s: S) -> Result<S::Ok, S::Error> {
        v.map(|n| n.to_string()).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
        match Option::<String>::deserialize(d)? {
            None => Ok(None),
            Some(text) => super::u64_string::parse_canonical(&text)
                .map(Some)
                .map_err(serde::de::Error::custom),
        }
    }
}
