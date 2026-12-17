//! Top-level datagram codecs for `Ping`, `Pong`, `Confirmed`, and `ConfirmedAck` (rules 21, 25, 27a, 34, 36).

use crate::start::PROTOCOL_VERSION;
use crate::wire::inputs_dg::{InputsDatagram, decode_inputs_body, encode_inputs_body};
use crate::wire::runs::{encode_merged_run, read_merged_run};
use crate::wire::{
    DatagramKind, Header, MAX_DATAGRAM, Reader, WireError, encode_header, read_header,
};
use fixed::StateHash;
use game::Inputs;

/// Maximum ticks carried per slot run or confirmed batch in one datagram (rules 17, 34).
pub const MAX_RUN_TICKS: usize = 64;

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
        other => {
            return Err(WireError::UnknownKind {
                offset: 4,
                kind: other as u8,
            });
        }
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
