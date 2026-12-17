//! Top-level datagram codecs for `Ping`, `Pong`, `Confirmed`, and `ConfirmedAck` (rules 21, 25, 27a, 34, 36).

use crate::start::PROTOCOL_VERSION;
use crate::wire::inputs_dg::{InputsDatagram, decode_inputs_body, encode_inputs_body};
use crate::wire::runs::{encode_merged_run, read_merged_run};
use crate::wire::{
    DatagramKind, HEADER_LEN, Header, MAX_DATAGRAM, Reader, WireError, encode_header, read_header,
};
use fixed::StateHash;
use game::Inputs;

/// Maximum ticks carried per slot run or confirmed batch in one datagram (rules 17, 34).
pub const MAX_RUN_TICKS: usize = 64;
/// Fixed per-segment framing overhead inside a `Segment` datagram (seq + ack + flags + len).
pub const SEGMENT_OVERHEAD: usize = 11;
/// Maximum payload bytes carried by one `Segment` datagram (`MAX_DATAGRAM - HEADER_LEN - 11`).
pub const MAX_SEGMENT_PAYLOAD: usize = MAX_DATAGRAM - HEADER_LEN - SEGMENT_OVERHEAD;
/// Segment flag marking the first fragment of a reliable message.
pub const SEG_FIRST: u8 = 1 << 0;
/// Segment flag marking the last fragment of a reliable message.
pub const SEG_LAST: u8 = 1 << 1;

/// One segment of the per-link reliable ordered channel (rules 27, 27a).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SegmentDatagram {
    /// 1-based data segment sequence number, or `0` for an ACK-only segment.
    pub seq: u32,
    /// Cumulative acknowledgement of the highest contiguous data `seq` received.
    pub ack: u32,
    /// Bit 0 (`SEG_FIRST`) and bit 1 (`SEG_LAST`); `0` for ACK-only segments.
    pub frag_flags: u8,
    pub payload: Vec<u8>,
}

/// Confirmed merged-input stream datagram for spectators and joiners (rules 26, 27a, 34).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfirmedDatagram {
    pub first_tick: u32,
    pub inputs: Vec<Inputs>,
    pub checksums: Vec<(u32, StateHash)>,
}

/// Unreliable datagram body variants (rule 27a).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Datagram {
    Inputs(InputsDatagram),
    Ping { stamp: u32 },
    Pong { stamp: u32 },
    Confirmed(ConfirmedDatagram),
    ConfirmedAck { ack_tick: Option<u32> },
    Segment(SegmentDatagram),
}

impl Datagram {
    /// Wire [`DatagramKind`] matching this body.
    pub fn kind(&self) -> DatagramKind {
        match self {
            Self::Inputs(_) => DatagramKind::Inputs,
            Self::Ping { .. } => DatagramKind::Ping,
            Self::Pong { .. } => DatagramKind::Pong,
            Self::Confirmed(_) => DatagramKind::Confirmed,
            Self::ConfirmedAck { .. } => DatagramKind::ConfirmedAck,
            Self::Segment(_) => DatagramKind::Segment,
        }
    }
}

/// Encodes `header` and `datagram`, enforcing protocol invariants and `MAX_DATAGRAM` (rules 25, 26).
pub fn encode_datagram(header: &Header, datagram: &Datagram) -> Result<Vec<u8>, WireError> {
    if header.protocol != PROTOCOL_VERSION {
        return Err(WireError::UnsupportedVersion {
            found: header.protocol,
            expected: PROTOCOL_VERSION,
        });
    }
    if header.sender.is_reserved() {
        return Err(WireError::InvalidValue {
            offset: 10,
            what: "reserved sender PeerId",
        });
    }
    if header.kind != datagram.kind() {
        return Err(WireError::InvalidValue {
            offset: 4,
            what: "header kind does not match datagram body",
        });
    }
    let mut out = Vec::with_capacity(64);
    encode_header(header, &mut out);
    match datagram {
        Datagram::Inputs(msg) => encode_inputs_body(msg, &mut out)?,
        Datagram::Ping { stamp } | Datagram::Pong { stamp } => {
            out.extend_from_slice(&stamp.to_le_bytes());
        }
        Datagram::Confirmed(msg) => encode_confirmed_body(msg, &mut out)?,
        Datagram::ConfirmedAck { ack_tick } => match ack_tick {
            Some(t) => {
                out.push(1);
                out.extend_from_slice(&t.to_le_bytes());
            }
            None => out.push(0),
        },
        Datagram::Segment(seg) => encode_segment_body(seg, &mut out)?,
    }
    if out.len() > MAX_DATAGRAM {
        return Err(WireError::Oversize {
            len: out.len(),
            max: MAX_DATAGRAM,
        });
    }
    Ok(out)
}

/// Decodes a datagram from untrusted bytes, refusing oversize payloads, bad lengths, and trailing bytes.
pub fn decode_datagram(bytes: &[u8]) -> Result<(Header, Datagram), WireError> {
    if bytes.len() > MAX_DATAGRAM {
        return Err(WireError::Oversize {
            len: bytes.len(),
            max: MAX_DATAGRAM,
        });
    }
    let mut r = Reader::new(bytes);
    let header = read_header(&mut r)?;
    let body = match header.kind {
        DatagramKind::Inputs => Datagram::Inputs(decode_inputs_body(&mut r)?),
        DatagramKind::Ping => Datagram::Ping {
            stamp: r.read_u32()?,
        },
        DatagramKind::Pong => Datagram::Pong {
            stamp: r.read_u32()?,
        },
        DatagramKind::Confirmed => Datagram::Confirmed(decode_confirmed_body(&mut r)?),
        DatagramKind::ConfirmedAck => {
            let ack_tick = if r.read_bool_byte("ConfirmedAck presence")? {
                Some(r.read_u32()?)
            } else {
                None
            };
            Datagram::ConfirmedAck { ack_tick }
        }
        DatagramKind::Segment => Datagram::Segment(decode_segment_body(&mut r)?),
    };
    r.finish()?;
    Ok((header, body))
}

/// Encodes a `Confirmed` datagram, trimming from the newest end until it fits `MAX_DATAGRAM` (rule 34).
/// Returns `(bytes, trimmed)`. Any checksums past the trimmed end are dropped.
pub fn encode_confirmed_trimmed(
    header: &Header,
    msg: &ConfirmedDatagram,
) -> Result<(Vec<u8>, bool), WireError> {
    match encode_datagram(header, &Datagram::Confirmed(msg.clone())) {
        Ok(bytes) => return Ok((bytes, false)),
        Err(WireError::Oversize { .. }) => {}
        Err(err) => return Err(err),
    }
    let mut trimmed = msg.clone();
    while trimmed.inputs.len() > 1 {
        trimmed.inputs.pop();
        let end = u64::from(trimmed.first_tick) + trimmed.inputs.len() as u64;
        trimmed.checksums.retain(|&(t, _)| u64::from(t) < end);
        match encode_datagram(header, &Datagram::Confirmed(trimmed.clone())) {
            Ok(bytes) => return Ok((bytes, true)),
            Err(WireError::Oversize { .. }) => {}
            Err(err) => return Err(err),
        }
    }
    encode_datagram(header, &Datagram::Confirmed(trimmed)).map(|b| (b, true))
}

fn encode_confirmed_body(msg: &ConfirmedDatagram, out: &mut Vec<u8>) -> Result<(), WireError> {
    if msg.inputs.is_empty()
        || msg.inputs.len() > MAX_RUN_TICKS
        || msg.checksums.len() > MAX_RUN_TICKS
        || msg
            .first_tick
            .checked_add((msg.inputs.len() - 1) as u32)
            .is_none()
    {
        return Err(WireError::InvalidValue {
            offset: out.len(),
            what: "ConfirmedDatagram length or tick range out of bounds",
        });
    }
    let end = u64::from(msg.first_tick) + msg.inputs.len() as u64;
    let mut prev: Option<u32> = None;
    for &(tick, _) in &msg.checksums {
        if tick < msg.first_tick || u64::from(tick) >= end || prev.is_some_and(|p| tick <= p) {
            return Err(WireError::InvalidValue {
                offset: out.len(),
                what: "checksum tick out of range or not increasing",
            });
        }
        prev = Some(tick);
    }
    out.extend_from_slice(&msg.first_tick.to_le_bytes());
    encode_merged_run(&msg.inputs, out)?;
    out.push(msg.checksums.len() as u8);
    for &(tick, hash) in &msg.checksums {
        out.extend_from_slice(&tick.to_le_bytes());
        out.extend_from_slice(&hash.a.to_le_bytes());
        out.extend_from_slice(&hash.b.to_le_bytes());
    }
    Ok(())
}

fn decode_confirmed_body(r: &mut Reader<'_>) -> Result<ConfirmedDatagram, WireError> {
    let tick_off = r.pos();
    let first_tick = r.read_u32()?;
    let inputs = read_merged_run(r, MAX_RUN_TICKS)?;
    if first_tick.checked_add((inputs.len() - 1) as u32).is_none() {
        return Err(WireError::InvalidValue {
            offset: tick_off,
            what: "ConfirmedDatagram tick range overflows u32",
        });
    }
    let cs_count = read_bounded_count(r, MAX_RUN_TICKS, 12)?;
    let end = u64::from(first_tick) + inputs.len() as u64;
    let mut checksums = Vec::with_capacity(cs_count);
    let mut prev: Option<u32> = None;
    for _ in 0..cs_count {
        let off = r.pos();
        let tick = r.read_u32()?;
        let a = r.read_u32()?;
        let b = r.read_u32()?;
        if tick < first_tick || u64::from(tick) >= end || prev.is_some_and(|p| tick <= p) {
            return Err(WireError::InvalidValue {
                offset: off,
                what: "checksum tick out of range or not increasing",
            });
        }
        prev = Some(tick);
        checksums.push((tick, StateHash { a, b }));
    }
    Ok(ConfirmedDatagram {
        first_tick,
        inputs,
        checksums,
    })
}

pub(crate) fn read_bounded_count(
    r: &mut Reader<'_>,
    max_items: usize,
    min_item_bytes: usize,
) -> Result<usize, WireError> {
    let off = r.pos();
    let count = usize::from(r.read_u8()?);
    if count > max_items {
        return Err(WireError::InvalidValue {
            offset: off,
            what: "count exceeds protocol bound",
        });
    }
    let min_bytes = count.saturating_mul(min_item_bytes);
    if min_bytes > r.remaining() {
        return Err(WireError::TooLong {
            offset: off,
            claimed: min_bytes,
            remaining: r.remaining(),
        });
    }
    Ok(count)
}

fn encode_segment_body(seg: &SegmentDatagram, out: &mut Vec<u8>) -> Result<(), WireError> {
    if seg.payload.len() > MAX_SEGMENT_PAYLOAD
        || (seg.frag_flags & !(SEG_FIRST | SEG_LAST)) != 0
        || (seg.seq == 0 && (seg.frag_flags != 0 || !seg.payload.is_empty()))
    {
        return Err(WireError::InvalidValue {
            offset: out.len(),
            what: "invalid SegmentDatagram",
        });
    }
    out.extend_from_slice(&seg.seq.to_le_bytes());
    out.extend_from_slice(&seg.ack.to_le_bytes());
    out.push(seg.frag_flags);
    out.extend_from_slice(&(seg.payload.len() as u16).to_le_bytes());
    out.extend_from_slice(&seg.payload);
    Ok(())
}

fn decode_segment_body(r: &mut Reader<'_>) -> Result<SegmentDatagram, WireError> {
    let seq = r.read_u32()?;
    let ack = r.read_u32()?;
    let flags_off = r.pos();
    let frag_flags = r.read_u8()?;
    if (frag_flags & !(SEG_FIRST | SEG_LAST)) != 0 {
        return Err(WireError::InvalidValue {
            offset: flags_off,
            what: "unknown segment frag_flags bits",
        });
    }
    let len_off = r.pos();
    let len = usize::from(r.read_u16()?);
    if len > MAX_SEGMENT_PAYLOAD || len > r.remaining() {
        return Err(WireError::TooLong {
            offset: len_off,
            claimed: len,
            remaining: r.remaining(),
        });
    }
    if seq == 0 && (frag_flags != 0 || len != 0) {
        return Err(WireError::InvalidValue {
            offset: flags_off,
            what: "ACK-only segment must have zero flags and empty payload",
        });
    }
    let payload = r.read_bytes(len)?.to_vec();
    Ok(SegmentDatagram {
        seq,
        ack,
        frag_flags,
        payload,
    })
}
