//! `Inputs` datagram codec and newest-end trimming encoder (rules 17, 19, 26, 27a, 36).

use crate::wire::datagram::{Datagram, MAX_RUN_TICKS, encode_datagram, read_bounded_count};
use crate::wire::runs::{encode_slot_run, read_slot_run};
use crate::wire::{Header, Reader, WireError};
use crate::{PeerId, SlotInput};

/// Maximum per-peer ping echoes carried in one `Inputs` datagram (rule 19).
pub const MAX_ECHOES: usize = 16;

/// Newest contiguous tick received for one slot owned by `peer` (rule 17).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotAck {
    pub peer: PeerId,
    pub slot: u8,
    pub tick: u32,
}

/// Echo of the newest ping stamp received from `peer`, plus how many ms ago it arrived (rule 19).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PingEcho {
    pub peer: PeerId,
    pub stamp: u32,
    pub age_ms: u16,
}

/// One slot's contiguous run of inputs starting at `first_tick` (rules 17, 26).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotRun {
    pub slot: u8,
    pub first_tick: u32,
    pub inputs: Vec<SlotInput>,
}

/// Player-to-player input exchange datagram (rules 17, 19, 27a).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputsDatagram {
    pub roster_epoch: u32,
    pub current_tick: u32,
    pub ping_stamp: u32,
    pub advantage: i16,
    pub acks: Vec<SlotAck>,
    pub echoes: Vec<PingEcho>,
    pub runs: Vec<SlotRun>,
}

/// Encodes an `Inputs` datagram, trimming runs from their newest end until it fits `MAX_DATAGRAM` (rule 17).
/// Returns `(bytes, trimmed)`. The oldest tick of every slot run is always preserved.
pub fn encode_inputs_trimmed(
    header: &Header,
    msg: &InputsDatagram,
) -> Result<(Vec<u8>, bool), WireError> {
    match encode_datagram(header, &Datagram::Inputs(msg.clone())) {
        Ok(bytes) => return Ok((bytes, false)),
        Err(WireError::Oversize { .. }) => {}
        Err(err) => return Err(err),
    }
    let mut trimmed = msg.clone();
    loop {
        let Some(run) = trimmed
            .runs
            .iter_mut()
            .filter(|r| r.inputs.len() > 1)
            .max_by_key(|r| r.inputs.len())
        else {
            return encode_datagram(header, &Datagram::Inputs(trimmed)).map(|b| (b, true));
        };
        run.inputs.pop();
        match encode_datagram(header, &Datagram::Inputs(trimmed.clone())) {
            Ok(bytes) => return Ok((bytes, true)),
            Err(WireError::Oversize { .. }) => {}
            Err(err) => return Err(err),
        }
    }
}

pub(crate) fn encode_inputs_body(msg: &InputsDatagram, out: &mut Vec<u8>) -> Result<(), WireError> {
    if msg.acks.len() > 4 || msg.echoes.len() > MAX_ECHOES || msg.runs.len() > 4 {
        return Err(WireError::InvalidValue {
            offset: out.len(),
            what: "InputsDatagram count exceeds protocol bound",
        });
    }
    out.extend_from_slice(&msg.roster_epoch.to_le_bytes());
    out.extend_from_slice(&msg.current_tick.to_le_bytes());
    out.extend_from_slice(&msg.ping_stamp.to_le_bytes());
    out.extend_from_slice(&msg.advantage.to_le_bytes());
    out.push(msg.acks.len() as u8);
    let mut ack_slots = 0u8;
    for a in &msg.acks {
        if a.peer.is_reserved() || a.slot >= 4 || (ack_slots & (1 << a.slot)) != 0 {
            return Err(WireError::InvalidValue {
                offset: out.len(),
                what: "invalid or duplicate SlotAck",
            });
        }
        ack_slots |= 1 << a.slot;
        out.extend_from_slice(&a.peer.0.to_le_bytes());
        out.push(a.slot);
        out.extend_from_slice(&a.tick.to_le_bytes());
    }
    out.push(msg.echoes.len() as u8);
    for e in &msg.echoes {
        if e.peer.is_reserved() {
            return Err(WireError::InvalidValue {
                offset: out.len(),
                what: "reserved peer in PingEcho",
            });
        }
        out.extend_from_slice(&e.peer.0.to_le_bytes());
        out.extend_from_slice(&e.stamp.to_le_bytes());
        out.extend_from_slice(&e.age_ms.to_le_bytes());
    }
    out.push(msg.runs.len() as u8);
    let mut run_slots = 0u8;
    for run in &msg.runs {
        if run.slot >= 4
            || (run_slots & (1 << run.slot)) != 0
            || run.inputs.is_empty()
            || run.inputs.len() > MAX_RUN_TICKS
            || run
                .first_tick
                .checked_add((run.inputs.len() - 1) as u32)
                .is_none()
        {
            return Err(WireError::InvalidValue {
                offset: out.len(),
                what: "invalid SlotRun",
            });
        }
        run_slots |= 1 << run.slot;
        out.push(run.slot);
        out.extend_from_slice(&run.first_tick.to_le_bytes());
        encode_slot_run(&run.inputs, out)?;
    }
    Ok(())
}

pub(crate) fn decode_inputs_body(r: &mut Reader<'_>) -> Result<InputsDatagram, WireError> {
    let roster_epoch = r.read_u32()?;
    let current_tick = r.read_u32()?;
    let ping_stamp = r.read_u32()?;
    let advantage = r.read_i16()?;
    let ack_count = read_bounded_count(r, 4, 7)?;
    let mut acks = Vec::with_capacity(ack_count);
    let mut ack_slots = 0u8;
    for _ in 0..ack_count {
        let off = r.pos();
        let peer = PeerId(r.read_u16()?);
        let slot = r.read_u8()?;
        let tick = r.read_u32()?;
        if peer.is_reserved() || slot >= 4 || (ack_slots & (1 << slot)) != 0 {
            return Err(WireError::InvalidValue {
                offset: off,
                what: "invalid or duplicate SlotAck",
            });
        }
        ack_slots |= 1 << slot;
        acks.push(SlotAck { peer, slot, tick });
    }
    let echo_count = read_bounded_count(r, MAX_ECHOES, 8)?;
    let mut echoes = Vec::with_capacity(echo_count);
    for _ in 0..echo_count {
        let off = r.pos();
        let peer = PeerId(r.read_u16()?);
        let stamp = r.read_u32()?;
        let age_ms = r.read_u16()?;
        if peer.is_reserved() {
            return Err(WireError::InvalidValue {
                offset: off,
                what: "reserved peer in PingEcho",
            });
        }
        echoes.push(PingEcho {
            peer,
            stamp,
            age_ms,
        });
    }
    let run_count = read_bounded_count(r, 4, 11)?;
    let mut runs = Vec::with_capacity(run_count);
    let mut run_slots = 0u8;
    for _ in 0..run_count {
        let off = r.pos();
        let slot = r.read_u8()?;
        if slot >= 4 || (run_slots & (1 << slot)) != 0 {
            return Err(WireError::InvalidValue {
                offset: off,
                what: "invalid or duplicate SlotRun slot",
            });
        }
        run_slots |= 1 << slot;
        let first_tick = r.read_u32()?;
        let inputs = read_slot_run(r, MAX_RUN_TICKS)?;
        if first_tick.checked_add((inputs.len() - 1) as u32).is_none() {
            return Err(WireError::InvalidValue {
                offset: off,
                what: "SlotRun tick range overflows u32",
            });
        }
        runs.push(SlotRun {
            slot,
            first_tick,
            inputs,
        });
    }
    Ok(InputsDatagram {
        roster_epoch,
        current_tick,
        ping_stamp,
        advantage,
        acks,
        echoes,
        runs,
    })
}
