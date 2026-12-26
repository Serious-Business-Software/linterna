//! Wire encoding for RLE `SlotInput` runs and merged recorded `Inputs` (rule 26).

use crate::SlotInput;
use crate::wire::input::{
    LIFECYCLE_MASK, encode_slot_input, read_pointer, read_slot_input, read_slot_parts,
    read_ui_action, write_pointer, write_slot_parts, write_ui_action,
};
use crate::wire::{Reader, WireError};
use game::{Inputs, NetInputs, PlayerInput};

/// Encodes a non-empty run of [`SlotInput`]s with repeat counts (rule 26).
pub fn encode_slot_run(inputs: &[SlotInput], out: &mut Vec<u8>) -> Result<(), WireError> {
    let cleaned: Vec<SlotInput> = inputs.iter().map(|i| i.clamped()).collect();
    encode_rle(&cleaned, out, |item, buf| {
        encode_slot_input(item, buf);
        Ok(())
    })
}

/// Decodes a run of [`SlotInput`]s, refusing more than `max_ticks` ticks or trailing bytes.
pub fn decode_slot_run(bytes: &[u8], max_ticks: usize) -> Result<Vec<SlotInput>, WireError> {
    let mut r = Reader::new(bytes);
    let run = read_slot_run(&mut r, max_ticks)?;
    r.finish()?;
    Ok(run)
}

pub(crate) fn read_slot_run(
    r: &mut Reader<'_>,
    max_ticks: usize,
) -> Result<Vec<SlotInput>, WireError> {
    decode_rle(r, max_ticks, 2, read_slot_input)
}

/// Encodes one recorded online [`Inputs`] (merged inputs, rule 26) into `out`.
pub fn encode_merged_inputs(inputs: &Inputs, out: &mut Vec<u8>) -> Result<(), WireError> {
    let clean = inputs.clamped();
    let Some(net) = clean.net else {
        return Err(WireError::InvalidValue {
            offset: out.len(),
            what: "merged inputs require net field",
        });
    };
    out.push(net.present);
    out.push(net.ui_player);
    for s in 0..4 {
        if (net.present & (1 << s)) != 0 {
            let mut player = clean.players[s];
            player.buttons &= !LIFECYCLE_MASK;
            write_slot_parts(&player, clean.aim[s], net.pointers[s], None, out);
        }
    }
    match clean.mouse {
        Some(m) => {
            out.push(1);
            write_pointer(&m, out);
        }
        None => out.push(0),
    }
    match clean.ui {
        Some(action) => {
            out.push(1);
            write_ui_action(&action, out);
        }
        None => out.push(0),
    }
    Ok(())
}

/// Decodes one recorded online [`Inputs`] (rule 26), refusing trailing bytes or invalid fields.
pub fn decode_merged_inputs(bytes: &[u8]) -> Result<Inputs, WireError> {
    let mut r = Reader::new(bytes);
    let inputs = read_merged_inputs(&mut r)?;
    r.finish()?;
    Ok(inputs)
}

pub(crate) fn read_merged_inputs(r: &mut Reader<'_>) -> Result<Inputs, WireError> {
    let present_off = r.pos();
    let present = r.read_u8()?;
    if present & !0b1111 != 0 {
        return Err(WireError::InvalidValue {
            offset: present_off,
            what: "presence mask bits outside 0..4",
        });
    }
    let ui_player_off = r.pos();
    let ui_player = r.read_u8()?;
    if ui_player >= 4 {
        return Err(WireError::InvalidValue {
            offset: ui_player_off,
            what: "ui_player outside 0..4",
        });
    }
    let mut players = [PlayerInput::default(); 4];
    let mut aim = [None; 4];
    let mut pointers = [None; 4];
    for s in 0..4 {
        if (present & (1 << s)) != 0 {
            let (p, a, ptr, _) = read_slot_parts(r, false)?;
            players[s] = p;
            aim[s] = a;
            pointers[s] = ptr;
        }
    }
    let mouse = if r.read_bool_byte("mouse presence")? {
        Some(read_pointer(r)?)
    } else {
        None
    };
    let ui = if r.read_bool_byte("ui presence")? {
        Some(read_ui_action(r)?)
    } else {
        None
    };
    if ui.is_none() && ui_player != 0 {
        return Err(WireError::InvalidValue {
            offset: ui_player_off,
            what: "non-zero ui_player without ui action",
        });
    }
    Ok(Inputs {
        players,
        mouse,
        aim,
        ui,
        net: Some(NetInputs {
            present,
            ui_player,
            pointers,
        }),
        signal: None,
        motion: None,
        fingers: [None; 5],
        face: None,
        crank: None,
    })
}

/// Encodes a non-empty run of merged [`Inputs`] with repeat counts (rule 26).
pub fn encode_merged_run(inputs: &[Inputs], out: &mut Vec<u8>) -> Result<(), WireError> {
    let mut cleaned = Vec::with_capacity(inputs.len());
    for inp in inputs {
        let mut c = inp.clamped();
        if c.net.is_none() {
            return Err(WireError::InvalidValue {
                offset: out.len(),
                what: "merged inputs require net field",
            });
        }
        for p in &mut c.players {
            p.buttons &= !LIFECYCLE_MASK;
        }
        // Never sent, so they must not split a run of otherwise equal ticks either.
        (c.motion, c.fingers, c.face, c.crank) = (None, [None; 5], None, None);
        cleaned.push(c);
    }
    encode_rle(&cleaned, out, encode_merged_inputs)
}

/// Decodes a run of merged [`Inputs`], refusing more than `max_ticks` ticks or trailing bytes.
pub fn decode_merged_run(bytes: &[u8], max_ticks: usize) -> Result<Vec<Inputs>, WireError> {
    let mut r = Reader::new(bytes);
    let run = read_merged_run(&mut r, max_ticks)?;
    r.finish()?;
    Ok(run)
}

pub(crate) fn read_merged_run(
    r: &mut Reader<'_>,
    max_ticks: usize,
) -> Result<Vec<Inputs>, WireError> {
    decode_rle(r, max_ticks, 5, read_merged_inputs)
}

fn encode_rle<T: PartialEq>(
    items: &[T],
    out: &mut Vec<u8>,
    write_item: fn(&T, &mut Vec<u8>) -> Result<(), WireError>,
) -> Result<(), WireError> {
    if items.is_empty() {
        return Err(WireError::InvalidValue {
            offset: out.len(),
            what: "empty run",
        });
    }
    let count_pos = out.len();
    out.extend_from_slice(&0u32.to_le_bytes());
    let mut entries: u32 = 0;
    let mut i = 0;
    while i < items.len() {
        let mut rep: u8 = 1;
        while rep < u8::MAX
            && i + usize::from(rep) < items.len()
            && items[i + usize::from(rep)] == items[i]
        {
            rep += 1;
        }
        out.push(rep);
        write_item(&items[i], out)?;
        entries += 1;
        i += usize::from(rep);
    }
    out[count_pos..count_pos + 4].copy_from_slice(&entries.to_le_bytes());
    Ok(())
}

fn decode_rle<T: Copy>(
    r: &mut Reader<'_>,
    max_ticks: usize,
    min_entry_bytes: usize,
    read_item: fn(&mut Reader<'_>) -> Result<T, WireError>,
) -> Result<Vec<T>, WireError> {
    let count_off = r.pos();
    let entries = r.read_len_u32()?;
    if entries == 0 {
        return Err(WireError::InvalidValue {
            offset: count_off,
            what: "empty run",
        });
    }
    let min_bytes = entries.saturating_mul(min_entry_bytes);
    if min_bytes > r.remaining() {
        return Err(WireError::TooLong {
            offset: count_off,
            claimed: min_bytes,
            remaining: r.remaining(),
        });
    }
    if entries > max_ticks {
        return Err(WireError::TooLong {
            offset: count_off,
            claimed: entries,
            remaining: max_ticks,
        });
    }
    let mut out = Vec::with_capacity(entries);
    for _ in 0..entries {
        let rep_off = r.pos();
        let rep = usize::from(r.read_u8()?);
        if rep == 0 {
            return Err(WireError::InvalidValue {
                offset: rep_off,
                what: "zero repeat count",
            });
        }
        let next_len = out.len().saturating_add(rep);
        if next_len > max_ticks {
            return Err(WireError::TooLong {
                offset: rep_off,
                claimed: next_len,
                remaining: max_ticks,
            });
        }
        let item = read_item(r)?;
        out.resize(next_len, item);
    }
    Ok(out)
}
