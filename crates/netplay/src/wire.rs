//! Hand-written little-endian wire codec for rollback netcode datagrams (rules 25, 26, 36).

pub mod datagram;
pub mod input;
pub mod inputs_dg;
pub mod runs;

use crate::PeerId;
use crate::start::PROTOCOL_VERSION;

pub use datagram::{
    ConfirmedDatagram, Datagram, MAX_RUN_TICKS, MAX_SEGMENT_PAYLOAD, SEG_FIRST, SEG_LAST,
    SEGMENT_OVERHEAD, SegmentDatagram, decode_datagram, encode_confirmed_trimmed, encode_datagram,
};
pub use input::{decode_slot_input, encode_slot_input};
pub use inputs_dg::{
    InputsDatagram, MAX_ECHOES, PingEcho, SlotAck, SlotRun, encode_inputs_trimmed,
};
pub use runs::{
    decode_merged_inputs, decode_merged_run, decode_slot_run, encode_merged_inputs,
    encode_merged_run, encode_slot_run,
};

/// Two-byte magic prefix on every netplay datagram (rule 25).
pub const MAGIC: [u8; 2] = *b"LN";
/// Fixed datagram header length in bytes (rule 25).
pub const HEADER_LEN: usize = 12;
/// Maximum datagram payload length in bytes (rule 25).
pub const MAX_DATAGRAM: usize = 1200;

/// Why wire encoding or decoding failed (rules 25, 26, 36).
#[derive(thiserror::Error, Debug, Clone, PartialEq, Eq)]
pub enum WireError {
    #[error("unexpected end of datagram at offset {offset}: needed {needed}, {remaining} left")]
    Truncated {
        offset: usize,
        needed: usize,
        remaining: usize,
    },
    #[error("trailing bytes at offset {offset}: {count} extra bytes")]
    TrailingBytes { offset: usize, count: usize },
    #[error("claimed length {claimed} at offset {offset} exceeds remaining {remaining} bytes")]
    TooLong {
        offset: usize,
        claimed: usize,
        remaining: usize,
    },
    #[error("encoded datagram length {len} exceeds maximum {max} bytes")]
    Oversize { len: usize, max: usize },
    #[error("bad datagram magic {found:?}")]
    BadMagic { found: [u8; 2] },
    #[error("unsupported protocol version {found} (expected {expected})")]
    UnsupportedVersion { found: u16, expected: u16 },
    #[error("unknown datagram kind {kind} at offset {offset}")]
    UnknownKind { offset: usize, kind: u8 },
    #[error("invalid wire value at offset {offset}: {what}")]
    InvalidValue { offset: usize, what: &'static str },
}

/// Top-level datagram kinds on the wire (rule 27a).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum DatagramKind {
    Inputs = 1,
    Ping = 2,
    Pong = 3,
    Confirmed = 4,
    ConfirmedAck = 5,
    Segment = 6,
}

impl DatagramKind {
    /// Parses a wire kind byte, rejecting any unknown kind (rule 27a, rule 36).
    pub fn from_byte(offset: usize, kind: u8) -> Result<Self, WireError> {
        match kind {
            1 => Ok(Self::Inputs),
            2 => Ok(Self::Ping),
            3 => Ok(Self::Pong),
            4 => Ok(Self::Confirmed),
            5 => Ok(Self::ConfirmedAck),
            6 => Ok(Self::Segment),
            _ => Err(WireError::UnknownKind { offset, kind }),
        }
    }
}

/// 12-byte datagram header (rule 25).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    pub protocol: u16,
    pub kind: DatagramKind,
    pub flags: u8,
    pub match_id_low: u32,
    pub sender: PeerId,
}

/// Appends `header` as 12 little-endian bytes.
pub fn encode_header(header: &Header, out: &mut Vec<u8>) {
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&header.protocol.to_le_bytes());
    out.push(header.kind as u8);
    out.push(header.flags);
    out.extend_from_slice(&header.match_id_low.to_le_bytes());
    out.extend_from_slice(&header.sender.0.to_le_bytes());
}

/// Decodes a standalone 12-byte header, refusing wrong magic, version, kind, reserved sender, or trailing bytes.
pub fn decode_header(bytes: &[u8]) -> Result<Header, WireError> {
    let mut r = Reader::new(bytes);
    let header = read_header(&mut r)?;
    r.finish()?;
    Ok(header)
}

pub(crate) fn read_header(r: &mut Reader<'_>) -> Result<Header, WireError> {
    let m = r.read_bytes(2)?;
    let magic = [m[0], m[1]];
    if magic != MAGIC {
        return Err(WireError::BadMagic { found: magic });
    }
    let protocol = r.read_u16()?;
    if protocol != PROTOCOL_VERSION {
        return Err(WireError::UnsupportedVersion {
            found: protocol,
            expected: PROTOCOL_VERSION,
        });
    }
    let kind_off = r.pos();
    let kind = DatagramKind::from_byte(kind_off, r.read_u8()?)?;
    let flags = r.read_u8()?;
    let match_id_low = r.read_u32()?;
    let sender_off = r.pos();
    let sender = PeerId(r.read_u16()?);
    if sender.is_reserved() {
        return Err(WireError::InvalidValue {
            offset: sender_off,
            what: "reserved sender PeerId",
        });
    }
    Ok(Header {
        protocol,
        kind,
        flags,
        match_id_low,
        sender,
    })
}

/// Bounds-checked cursor over untrusted network bytes; never panics or over-allocates.
pub(crate) struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    pub(crate) fn pos(&self) -> usize {
        self.pos
    }

    pub(crate) fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    pub(crate) fn read_bytes(&mut self, n: usize) -> Result<&'a [u8], WireError> {
        let remaining = self.remaining();
        if n > remaining {
            return Err(WireError::Truncated {
                offset: self.pos,
                needed: n,
                remaining,
            });
        }
        let start = self.pos;
        self.pos += n;
        Ok(&self.buf[start..self.pos])
    }

    pub(crate) fn read_u8(&mut self) -> Result<u8, WireError> {
        Ok(self.read_bytes(1)?[0])
    }

    pub(crate) fn read_i8(&mut self) -> Result<i8, WireError> {
        Ok(self.read_u8()? as i8)
    }

    pub(crate) fn read_u16(&mut self) -> Result<u16, WireError> {
        let b = self.read_bytes(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    pub(crate) fn read_i16(&mut self) -> Result<i16, WireError> {
        let b = self.read_bytes(2)?;
        Ok(i16::from_le_bytes([b[0], b[1]]))
    }

    pub(crate) fn read_u32(&mut self) -> Result<u32, WireError> {
        let b = self.read_bytes(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub(crate) fn read_i32(&mut self) -> Result<i32, WireError> {
        let b = self.read_bytes(4)?;
        Ok(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// Reads a `u32` count and rejects values exceeding `self.remaining()` before allocating.
    pub(crate) fn read_len_u32(&mut self) -> Result<usize, WireError> {
        let offset = self.pos;
        let raw = self.read_u32()?;
        let remaining = self.remaining();
        let Ok(claimed) = usize::try_from(raw) else {
            return Err(WireError::TooLong {
                offset,
                claimed: usize::MAX,
                remaining,
            });
        };
        if claimed > remaining {
            return Err(WireError::TooLong {
                offset,
                claimed,
                remaining,
            });
        }
        Ok(claimed)
    }

    pub(crate) fn read_bool_byte(&mut self, what: &'static str) -> Result<bool, WireError> {
        let offset = self.pos;
        match self.read_u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(WireError::InvalidValue { offset, what }),
        }
    }

    pub(crate) fn finish(&self) -> Result<(), WireError> {
        let rem = self.remaining();
        if rem != 0 {
            return Err(WireError::TrailingBytes {
                offset: self.pos,
                count: rem,
            });
        }
        Ok(())
    }
}
