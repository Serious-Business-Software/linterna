//! Keyed IDs: engine-owned body and collider IDs with bit 63 set, derived from what they stand for
//! (shapes and maps contract, fixed rule 6). They skip the high-water rule, may be inserted again
//! after removal and are refused while live, so the same static content always gets the same IDs.

use crate::*;
use std::collections::BTreeSet;
use world::ChunkCoord;
use world::shapes::ShapeId;

/// The keyed bit.
pub const KEYED: u64 = 1 << 63;
/// The static body every streamed collider hangs on (kind 0).
pub const STREAM_BODY: BodyId = BodyId(KEYED);
/// The largest layer index a keyed ID can hold (4 bits).
pub const MAX_LAYER: u8 = 15;

const CHUNK_TILES: u64 = 1;
const SHAPE_PIECE: u64 = 2;
const AXIS_BITS: u32 = 28;
const AXIS_MASK: u64 = (1 << AXIS_BITS) - 1;

/// What a keyed collider ID stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyedCollider {
    ChunkTiles {
        layer: u8,
        chunk: ChunkCoord,
    },
    ShapePiece {
        layer: u8,
        shape: ShapeId,
        ring: u16,
        piece: u16,
    },
}

/// Whether a raw ID is keyed.
pub const fn is_keyed(raw: u64) -> bool {
    raw & KEYED != 0
}

fn header(kind: u64, layer: u8) -> Result<u64, PhysicsError> {
    match layer <= MAX_LAYER {
        true => Ok(KEYED | kind << 60 | u64::from(layer) << 56),
        false => Err(PhysicsError::InvalidValue("keyed layer")),
    }
}

/// The collider of one tile chunk's solid tiles on a tile layer: both chunk axes as 28-bit two's
/// complement, which covers every chunk of an `i32` tile coordinate.
pub fn chunk_tiles(layer: u8, chunk: ChunkCoord) -> Result<ColliderId, PhysicsError> {
    let range = -(1i32 << (AXIS_BITS - 1))..(1 << (AXIS_BITS - 1));
    if !range.contains(&chunk.x) || !range.contains(&chunk.y) {
        return Err(PhysicsError::InvalidValue("keyed chunk"));
    }
    let axis = |v: i32| v as u64 & AXIS_MASK;
    Ok(ColliderId(
        header(CHUNK_TILES, layer)? | axis(chunk.x) << AXIS_BITS | axis(chunk.y),
    ))
}

/// The collider of one boundary run of a shape: ring in 9 bits and piece in 15.
pub fn shape_collider(
    layer: u8,
    id: ShapeId,
    ring: u16,
    piece: u16,
) -> Result<ColliderId, PhysicsError> {
    if ring >= 1 << 9 || piece >= 1 << 15 {
        return Err(PhysicsError::InvalidValue("keyed shape piece"));
    }
    let fields = u64::from(id.0) << 24 | u64::from(ring) << 15 | u64::from(piece);
    Ok(ColliderId(header(SHAPE_PIECE, layer)? | fields))
}

/// What a keyed collider ID stands for, or `None` for an unkeyed or unknown one.
pub fn decode_collider(id: ColliderId) -> Option<KeyedCollider> {
    let raw = id.0;
    let layer = (raw >> 56 & 0xf) as u8;
    let signed = |v: u64| ((v << 36) as i64 >> 36) as i32;
    match (is_keyed(raw), raw >> 60 & 0x7) {
        (true, CHUNK_TILES) => Some(KeyedCollider::ChunkTiles {
            layer,
            chunk: ChunkCoord {
                x: signed(raw >> AXIS_BITS & AXIS_MASK),
                y: signed(raw & AXIS_MASK),
            },
        }),
        (true, SHAPE_PIECE) => Some(KeyedCollider::ShapePiece {
            layer,
            shape: ShapeId((raw >> 24) as u32),
            ring: (raw >> 15 & 0x1ff) as u16,
            piece: (raw & 0x7fff) as u16,
        }),
        _ => None,
    }
}

/// Keyed colliders a batch removes and then inserts again. Each is a new collider: its warm-start
/// rows are dropped, and with [`SensorSet::transitions_reinserted`] its sensor pairs leave and enter.
pub fn reinserted(commands: &[PhysicsCommand]) -> BTreeSet<ColliderId> {
    let mut removed = BTreeSet::new();
    let mut again = BTreeSet::new();
    for command in commands {
        match command {
            PhysicsCommand::RemoveCollider(id) if is_keyed(id.0) => {
                removed.insert(*id);
            }
            PhysicsCommand::InsertCollider(id, _) if removed.contains(id) => {
                again.insert(*id);
            }
            _ => {}
        }
    }
    again
}
