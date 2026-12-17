//! Wire encoding for `SlotInput`, pointers, and `UiAction` (rule 26).

use crate::SlotInput;
use crate::wire::{Reader, WireError};
use fixed::{CHUNK_MASK, Fx, WorldPos};
use game::{MouseInput, PlayerInput, UiAction, UiText, WidgetId, buttons};

pub(crate) const LIFECYCLE_MASK: u16 = buttons::BACKGROUNDED | buttons::RESUMED;

const BIT_AXIS: u8 = 1 << 0;
const BIT_BUTTONS: u8 = 1 << 1;
const BIT_AIM: u8 = 1 << 2;
const BIT_POINTER: u8 = 1 << 3;
const BIT_UI: u8 = 1 << 4;

/// Encodes one canonical [`SlotInput`] into `out` (at most 58 bytes, rule 26).
pub fn encode_slot_input(input: &SlotInput, out: &mut Vec<u8>) {
    let clean = input.clamped();
    write_slot_parts(&clean.player, clean.aim, clean.pointer, clean.ui, out);
}

/// Decodes one [`SlotInput`] from `bytes` (refusing trailing bytes or non-canonical values).
pub fn decode_slot_input(bytes: &[u8]) -> Result<SlotInput, WireError> {
    let mut r = Reader::new(bytes);
    let slot = read_slot_input(&mut r)?;
    r.finish()?;
    Ok(slot)
}

pub(crate) fn read_slot_input(r: &mut Reader<'_>) -> Result<SlotInput, WireError> {
    let (player, aim, pointer, ui) = read_slot_parts(r, true)?;
    Ok(SlotInput {
        player,
        aim,
        pointer,
        ui,
    })
}

pub(crate) fn write_slot_parts(
    player: &PlayerInput,
    aim: Option<[i16; 2]>,
    pointer: Option<MouseInput>,
    ui: Option<UiAction>,
    out: &mut Vec<u8>,
) {
    let mask = (u8::from(player.axis != [0, 0]) * BIT_AXIS)
        | (u8::from(player.buttons != 0) * BIT_BUTTONS)
        | (u8::from(aim.is_some()) * BIT_AIM)
        | (u8::from(pointer.is_some()) * BIT_POINTER)
        | (u8::from(ui.is_some()) * BIT_UI);
    out.push(mask);
    if (mask & BIT_AXIS) != 0 {
        out.extend_from_slice(&[player.axis[0] as u8, player.axis[1] as u8]);
    }
    if (mask & BIT_BUTTONS) != 0 {
        out.extend_from_slice(&player.buttons.to_le_bytes());
    }
    if let Some([x, y]) = aim {
        out.extend_from_slice(&x.to_le_bytes());
        out.extend_from_slice(&y.to_le_bytes());
    }
    if let Some(m) = pointer {
        write_pointer(&m, out);
    }
    if let Some(action) = ui {
        write_ui_action(&action, out);
    }
}

pub(crate) type SlotParts = (
    PlayerInput,
    Option<[i16; 2]>,
    Option<MouseInput>,
    Option<UiAction>,
);

pub(crate) fn read_slot_parts(r: &mut Reader<'_>, allow_ui: bool) -> Result<SlotParts, WireError> {
    let mask_off = r.pos();
    let mask = r.read_u8()?;
    let allowed = if allow_ui { 0x1F } else { 0x0F };
    if (mask & !allowed) != 0 {
        return Err(WireError::InvalidValue {
            offset: mask_off,
            what: "unknown slot presence bits",
        });
    }
    let axis = if (mask & BIT_AXIS) != 0 {
        let off = r.pos();
        let (x, y) = (r.read_i8()?, r.read_i8()?);
        if !(-1..=1).contains(&x) || !(-1..=1).contains(&y) || (x == 0 && y == 0) {
            return Err(WireError::InvalidValue {
                offset: off,
                what: "non-canonical or out-of-range axis",
            });
        }
        [x, y]
    } else {
        [0, 0]
    };
    let buttons = if (mask & BIT_BUTTONS) != 0 {
        let off = r.pos();
        let b = r.read_u16()?;
        if b == 0 || (b & LIFECYCLE_MASK) != 0 {
            return Err(WireError::InvalidValue {
                offset: off,
                what: "zero buttons or lifecycle bits set",
            });
        }
        b
    } else {
        0
    };
    let aim = if (mask & BIT_AIM) != 0 {
        let off = r.pos();
        let (x, y) = (r.read_i16()?, r.read_i16()?);
        if x == i16::MIN || y == i16::MIN || (x == 0 && y == 0) {
            return Err(WireError::InvalidValue {
                offset: off,
                what: "non-canonical aim",
            });
        }
        Some([x, y])
    } else {
        None
    };
    let pointer = if (mask & BIT_POINTER) != 0 {
        Some(read_pointer(r)?)
    } else {
        None
    };
    let ui = if (mask & BIT_UI) != 0 {
        Some(read_ui_action(r)?)
    } else {
        None
    };
    Ok((PlayerInput { axis, buttons }, aim, pointer, ui))
}

pub(crate) fn write_pointer(m: &MouseInput, out: &mut Vec<u8>) {
    for v in [
        m.pos.chunk[0],
        m.pos.chunk[1],
        m.pos.local[0].0,
        m.pos.local[1].0,
    ] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.push(m.buttons);
    out.extend_from_slice(&m.wheel.to_le_bytes());
}

pub(crate) fn read_pointer(r: &mut Reader<'_>) -> Result<MouseInput, WireError> {
    let (cx, cy) = (r.read_i32()?, r.read_i32()?);
    let local_off = r.pos();
    let (lx, ly) = (r.read_i32()?, r.read_i32()?);
    if (lx & !CHUNK_MASK) != 0 || (ly & !CHUNK_MASK) != 0 {
        return Err(WireError::InvalidValue {
            offset: local_off,
            what: "non-canonical pointer local",
        });
    }
    Ok(MouseInput {
        pos: WorldPos {
            chunk: [cx, cy],
            local: [Fx(lx), Fx(ly)],
        },
        buttons: r.read_u8()?,
        wheel: r.read_i16()?,
    })
}

pub(crate) fn write_ui_action(action: &UiAction, out: &mut Vec<u8>) {
    match *action {
        UiAction::Focus(WidgetId(id)) => {
            out.push(0);
            out.extend_from_slice(&id.to_le_bytes());
        }
        UiAction::Activate(WidgetId(id)) => {
            out.push(1);
            out.extend_from_slice(&id.to_le_bytes());
        }
        UiAction::Alternate(WidgetId(id)) => {
            out.push(2);
            out.extend_from_slice(&id.to_le_bytes());
        }
        UiAction::Set(WidgetId(id), val) => {
            out.push(3);
            out.extend_from_slice(&id.to_le_bytes());
            out.extend_from_slice(&val.to_le_bytes());
        }
        UiAction::Move {
            from: WidgetId(a),
            to: WidgetId(b),
        } => {
            out.push(4);
            out.extend_from_slice(&a.to_le_bytes());
            out.extend_from_slice(&b.to_le_bytes());
        }
        UiAction::Text {
            field: WidgetId(f),
            chunk,
            last,
        } => {
            out.push(5);
            out.extend_from_slice(&f.to_le_bytes());
            let s = chunk.as_str().as_bytes();
            out.push(s.len() as u8);
            out.extend_from_slice(s);
            out.push(u8::from(last));
        }
        UiAction::Back => out.push(6),
    }
}

pub(crate) fn read_ui_action(r: &mut Reader<'_>) -> Result<UiAction, WireError> {
    let tag_off = r.pos();
    match r.read_u8()? {
        0 => Ok(UiAction::Focus(WidgetId(r.read_u32()?))),
        1 => Ok(UiAction::Activate(WidgetId(r.read_u32()?))),
        2 => Ok(UiAction::Alternate(WidgetId(r.read_u32()?))),
        3 => Ok(UiAction::Set(WidgetId(r.read_u32()?), r.read_i32()?)),
        4 => Ok(UiAction::Move {
            from: WidgetId(r.read_u32()?),
            to: WidgetId(r.read_u32()?),
        }),
        5 => {
            let field = WidgetId(r.read_u32()?);
            let len_off = r.pos();
            let len = usize::from(r.read_u8()?);
            if len > UiText::CAPACITY {
                return Err(WireError::InvalidValue {
                    offset: len_off,
                    what: "UiText exceeds 23 bytes",
                });
            }
            if len > r.remaining() {
                return Err(WireError::TooLong {
                    offset: len_off,
                    claimed: len,
                    remaining: r.remaining(),
                });
            }
            let raw = r.read_bytes(len)?;
            let text = std::str::from_utf8(raw).map_err(|_| WireError::InvalidValue {
                offset: len_off,
                what: "invalid UTF-8 in UiText",
            })?;
            let chunk = UiText::new(text).ok_or(WireError::InvalidValue {
                offset: len_off,
                what: "UiText exceeds 23 bytes",
            })?;
            let last = r.read_bool_byte("UiAction::Text last flag")?;
            Ok(UiAction::Text { field, chunk, last })
        }
        6 => Ok(UiAction::Back),
        _ => Err(WireError::InvalidValue {
            offset: tag_off,
            what: "unknown UiAction tag",
        }),
    }
}
