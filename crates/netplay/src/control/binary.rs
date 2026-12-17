//! Binary bulk control message bodies (`ReplayChunk`, `HistoryChunk`, `StateChunk`, rules 26, 27, 36).

use crate::control::{ControlError, ControlMessage};
use crate::reliable::MAX_MESSAGE_BYTES;
use crate::wire::runs::{encode_merged_run, read_merged_run};
use crate::wire::{Reader, WireError};
use fixed::StateHash;
use game::Inputs;

/// Maximum hashes carried in one `ReplayChunk` (rule 24 allows `checksum_every + 1 <= 601`).
pub const MAX_REPLAY_CHUNK_HASHES: usize = 4096;
/// Maximum ticks carried in one `HistoryChunk` (rules 26, 27, 34; caps RLE expansion).
pub const MAX_HISTORY_CHUNK_TICKS: usize = 2048;

pub(crate) fn encode_replay_chunk(
    start_tick: u32,
    hashes: &[StateHash],
    out: &mut Vec<u8>,
) -> Result<(), ControlError> {
    if hashes.is_empty()
        || hashes.len() > MAX_REPLAY_CHUNK_HASHES
        || start_tick.checked_add((hashes.len() - 1) as u32).is_none()
    {
        return Err(ControlError::Invalid(
            "ReplayChunk hash count or tick range out of bounds",
        ));
    }
    out.extend_from_slice(&start_tick.to_le_bytes());
    out.extend_from_slice(&(hashes.len() as u32).to_le_bytes());
    for h in hashes {
        out.extend_from_slice(&h.a.to_le_bytes());
        out.extend_from_slice(&h.b.to_le_bytes());
    }
    Ok(())
}

pub(crate) fn decode_replay_chunk(bytes: &[u8]) -> Result<ControlMessage, ControlError> {
    let mut r = Reader::new(bytes);
    let start_tick = r.read_u32()?;
    let count_off = r.pos();
    let count = r.read_len_u32()?;
    if count == 0
        || count > MAX_REPLAY_CHUNK_HASHES
        || start_tick.checked_add((count - 1) as u32).is_none()
    {
        return Err(ControlError::Invalid(
            "ReplayChunk hash count or tick range out of bounds",
        ));
    }
    let needed = count.saturating_mul(8);
    if needed > r.remaining() {
        return Err(ControlError::Wire(WireError::TooLong {
            offset: count_off,
            claimed: needed,
            remaining: r.remaining(),
        }));
    }
    let mut hashes = Vec::with_capacity(count);
    for _ in 0..count {
        let a = r.read_u32()?;
        let b = r.read_u32()?;
        hashes.push(StateHash { a, b });
    }
    r.finish()?;
    Ok(ControlMessage::ReplayChunk { start_tick, hashes })
}

pub(crate) fn encode_history_chunk(
    first_tick: u32,
    inputs: &[Inputs],
    checksums: &[(u32, StateHash)],
    out: &mut Vec<u8>,
) -> Result<(), ControlError> {
    if inputs.is_empty()
        || inputs.len() > MAX_HISTORY_CHUNK_TICKS
        || checksums.len() > inputs.len()
        || first_tick.checked_add((inputs.len() - 1) as u32).is_none()
    {
        return Err(ControlError::Invalid(
            "HistoryChunk length or tick range out of bounds",
        ));
    }
    let end = u64::from(first_tick) + inputs.len() as u64;
    let mut prev: Option<u32> = None;
    for &(tick, _) in checksums {
        if tick < first_tick || u64::from(tick) >= end || prev.is_some_and(|p| tick <= p) {
            return Err(ControlError::Invalid(
                "HistoryChunk checksum tick out of range or not increasing",
            ));
        }
        prev = Some(tick);
    }
    out.extend_from_slice(&first_tick.to_le_bytes());
    encode_merged_run(inputs, out)?;
    out.extend_from_slice(&(checksums.len() as u32).to_le_bytes());
    for &(tick, h) in checksums {
        out.extend_from_slice(&tick.to_le_bytes());
        out.extend_from_slice(&h.a.to_le_bytes());
        out.extend_from_slice(&h.b.to_le_bytes());
    }
    Ok(())
}

pub(crate) fn decode_history_chunk(bytes: &[u8]) -> Result<ControlMessage, ControlError> {
    let mut r = Reader::new(bytes);
    let first_tick = r.read_u32()?;
    let inputs = read_merged_run(&mut r, MAX_HISTORY_CHUNK_TICKS)?;
    if first_tick.checked_add((inputs.len() - 1) as u32).is_none() {
        return Err(ControlError::Invalid(
            "HistoryChunk tick range overflows u32",
        ));
    }
    let cs_off = r.pos();
    let cs_count = r.read_len_u32()?;
    let needed = cs_count.saturating_mul(12);
    if needed > r.remaining() {
        return Err(ControlError::Wire(WireError::TooLong {
            offset: cs_off,
            claimed: needed,
            remaining: r.remaining(),
        }));
    }
    if cs_count > inputs.len() {
        return Err(ControlError::Invalid(
            "HistoryChunk checksum count exceeds tick count",
        ));
    }
    let end = u64::from(first_tick) + inputs.len() as u64;
    let mut checksums = Vec::with_capacity(cs_count);
    let mut prev: Option<u32> = None;
    for _ in 0..cs_count {
        let tick = r.read_u32()?;
        let a = r.read_u32()?;
        let b = r.read_u32()?;
        if tick < first_tick || u64::from(tick) >= end || prev.is_some_and(|p| tick <= p) {
            return Err(ControlError::Invalid(
                "HistoryChunk checksum tick out of range or not increasing",
            ));
        }
        prev = Some(tick);
        checksums.push((tick, StateHash { a, b }));
    }
    r.finish()?;
    Ok(ControlMessage::HistoryChunk {
        first_tick,
        inputs,
        checksums,
    })
}

pub(crate) fn encode_state_chunk(
    tick: u32,
    total_bytes: u32,
    offset: u32,
    data: &[u8],
    out: &mut Vec<u8>,
) -> Result<(), ControlError> {
    if total_bytes == 0
        || data.is_empty()
        || total_bytes as usize > MAX_MESSAGE_BYTES
        || u64::from(offset) + data.len() as u64 > u64::from(total_bytes)
    {
        return Err(ControlError::Invalid("StateChunk bounds invalid"));
    }
    out.extend_from_slice(&tick.to_le_bytes());
    out.extend_from_slice(&total_bytes.to_le_bytes());
    out.extend_from_slice(&offset.to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
    Ok(())
}

pub(crate) fn decode_state_chunk(bytes: &[u8]) -> Result<ControlMessage, ControlError> {
    let mut r = Reader::new(bytes);
    let tick = r.read_u32()?;
    let total_bytes = r.read_u32()?;
    let offset = r.read_u32()?;
    let len = r.read_len_u32()?;
    if total_bytes == 0
        || len == 0
        || total_bytes as usize > MAX_MESSAGE_BYTES
        || u64::from(offset) + len as u64 > u64::from(total_bytes)
    {
        return Err(ControlError::Invalid("StateChunk bounds invalid"));
    }
    let data = r.read_bytes(len)?.to_vec();
    r.finish()?;
    Ok(ControlMessage::StateChunk {
        tick,
        total_bytes,
        offset,
        data,
    })
}
