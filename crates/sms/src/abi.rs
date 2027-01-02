//! Fixed-size binary wire format (`ABI_BYTES`) linking `sms::Runner` in Wasm linear memory to the Z80 VBlank uploader.

use crate::psg::MAX_PSG_BYTES_PER_FRAME;
use crate::vdp::{CRAM_BYTES, MAX_SPRITES, MAX_TILES, NAME_TABLE_WORDS, TILE_BYTES, VdpFrame};
use alloc::vec::Vec;

pub const ABI_MAGIC: [u8; 4] = *b"SMS4";

pub const ABI_MAGIC_OFFSET: usize = 0;
pub const ABI_FLAGS_OFFSET: usize = 4;
pub const ABI_SCROLL_X_OFFSET: usize = 5;
pub const ABI_SCROLL_Y_OFFSET: usize = 6;
pub const ABI_PSG_LEN_OFFSET: usize = 7;
pub const ABI_TILE_COUNT_OFFSET: usize = 8;
pub const ABI_SPRITE_COUNT_OFFSET: usize = 10;
pub const ABI_CRAM_OFFSET: usize = 16;
pub const ABI_TILE_DIRTY_OFFSET: usize = 48;
pub const ABI_PSG_OFFSET: usize = 80;
pub const ABI_SAT_Y_OFFSET: usize = 112;
pub const ABI_SAT_XN_OFFSET: usize = 176;
pub const ABI_NAMETABLE_OFFSET: usize = 304;
pub const ABI_TILES_OFFSET: usize = 2096;
pub const ABI_BYTES: usize = ABI_TILES_OFFSET + MAX_TILES * TILE_BYTES;

pub mod dirty {
    pub const CRAM: u8 = 1 << 0;
    pub const NAMETABLE: u8 = 1 << 1;
    pub const SAT: u8 = 1 << 2;
    pub const TILES: u8 = 1 << 3;
    pub const SCROLL: u8 = 1 << 4;
}

/// Writes a delta between the previous frame stored in `out` (when `out` already starts with `ABI_MAGIC`) and `current`.
/// Unchanged tiles remain intact in `out` while `tile_dirty` marks ONLY tiles modified on this step.
pub fn write_delta(current: &VdpFrame, out: &mut [u8]) {
    assert!(
        out.len() >= ABI_BYTES,
        "ABI buffer too small: {} < {}",
        out.len(),
        ABI_BYTES
    );
    let has_prev = out[..4] == ABI_MAGIC;
    let prev_tile_count = if has_prev {
        usize::from(u16::from_le_bytes([
            out[ABI_TILE_COUNT_OFFSET],
            out[ABI_TILE_COUNT_OFFSET + 1],
        ]))
        .min(MAX_TILES)
    } else {
        0
    };

    out[ABI_MAGIC_OFFSET..ABI_MAGIC_OFFSET + 4].copy_from_slice(&ABI_MAGIC);
    let mut flags = 0u8;

    if !has_prev
        || out[ABI_SCROLL_X_OFFSET] != current.scroll_x
        || out[ABI_SCROLL_Y_OFFSET] != current.scroll_y
    {
        flags |= dirty::SCROLL;
    }
    out[ABI_SCROLL_X_OFFSET] = current.scroll_x;
    out[ABI_SCROLL_Y_OFFSET] = current.scroll_y;

    let psg_len = current.psg_cmds.len().min(MAX_PSG_BYTES_PER_FRAME);
    out[ABI_PSG_LEN_OFFSET] = psg_len as u8;
    out[ABI_PSG_OFFSET..ABI_PSG_OFFSET + MAX_PSG_BYTES_PER_FRAME].fill(0);
    out[ABI_PSG_OFFSET..ABI_PSG_OFFSET + psg_len].copy_from_slice(&current.psg_cmds[..psg_len]);

    let tile_count = current.tiles.len().min(MAX_TILES);
    let tc_bytes = (tile_count as u16).to_le_bytes();
    out[ABI_TILE_COUNT_OFFSET..ABI_TILE_COUNT_OFFSET + 2].copy_from_slice(&tc_bytes);
    out[ABI_SPRITE_COUNT_OFFSET] = current.sprite_count;

    if !has_prev || out[ABI_CRAM_OFFSET..ABI_CRAM_OFFSET + CRAM_BYTES] != current.cram {
        flags |= dirty::CRAM;
        out[ABI_CRAM_OFFSET..ABI_CRAM_OFFSET + CRAM_BYTES].copy_from_slice(&current.cram);
    }

    if !has_prev
        || out[ABI_SAT_Y_OFFSET..ABI_SAT_Y_OFFSET + MAX_SPRITES] != current.sat_y
        || out[ABI_SAT_XN_OFFSET..ABI_SAT_XN_OFFSET + MAX_SPRITES * 2] != current.sat_xn
    {
        flags |= dirty::SAT;
        out[ABI_SAT_Y_OFFSET..ABI_SAT_Y_OFFSET + MAX_SPRITES].copy_from_slice(&current.sat_y);
        out[ABI_SAT_XN_OFFSET..ABI_SAT_XN_OFFSET + MAX_SPRITES * 2]
            .copy_from_slice(&current.sat_xn);
    }

    let mut nt_changed = !has_prev;
    for (i, &word) in current.name_table.iter().enumerate() {
        let le = word.to_le_bytes();
        let dst = ABI_NAMETABLE_OFFSET + i * 2;
        if out[dst] != le[0] || out[dst + 1] != le[1] {
            out[dst] = le[0];
            out[dst + 1] = le[1];
            nt_changed = true;
        }
    }
    if nt_changed {
        flags |= dirty::NAMETABLE;
    }

    out[ABI_TILE_DIRTY_OFFSET..ABI_TILE_DIRTY_OFFSET + 32].fill(0);
    for (i, tile) in current.tiles.iter().take(MAX_TILES).enumerate() {
        let dst = ABI_TILES_OFFSET + i * TILE_BYTES;
        let changed = !has_prev || i >= prev_tile_count || &out[dst..dst + TILE_BYTES] != tile;
        if changed {
            flags |= dirty::TILES;
            out[ABI_TILE_DIRTY_OFFSET + (i >> 3)] |= 1u8 << (i & 7);
            out[dst..dst + TILE_BYTES].copy_from_slice(tile);
        }
    }

    out[ABI_FLAGS_OFFSET] = flags;
}

/// Reconstructs a full [`VdpFrame`] from an `ABI_BYTES` slice.
pub fn read_abi(bytes: &[u8]) -> Option<VdpFrame> {
    if bytes.len() < ABI_BYTES || bytes[..4] != ABI_MAGIC {
        return None;
    }
    let scroll_x = bytes[ABI_SCROLL_X_OFFSET];
    let scroll_y = bytes[ABI_SCROLL_Y_OFFSET];
    let psg_len = usize::from(bytes[ABI_PSG_LEN_OFFSET]).min(MAX_PSG_BYTES_PER_FRAME);
    let tile_count = usize::from(u16::from_le_bytes([
        bytes[ABI_TILE_COUNT_OFFSET],
        bytes[ABI_TILE_COUNT_OFFSET + 1],
    ]))
    .clamp(1, MAX_TILES);
    let sprite_count = bytes[ABI_SPRITE_COUNT_OFFSET].min(MAX_SPRITES as u8);

    let mut cram = [0u8; CRAM_BYTES];
    cram.copy_from_slice(&bytes[ABI_CRAM_OFFSET..ABI_CRAM_OFFSET + CRAM_BYTES]);

    let mut sat_y = [0u8; MAX_SPRITES];
    sat_y.copy_from_slice(&bytes[ABI_SAT_Y_OFFSET..ABI_SAT_Y_OFFSET + MAX_SPRITES]);

    let mut sat_xn = [0u8; MAX_SPRITES * 2];
    sat_xn.copy_from_slice(&bytes[ABI_SAT_XN_OFFSET..ABI_SAT_XN_OFFSET + MAX_SPRITES * 2]);

    let mut name_table = [0u16; NAME_TABLE_WORDS];
    for (i, slot) in name_table.iter_mut().enumerate() {
        let src = ABI_NAMETABLE_OFFSET + i * 2;
        *slot = u16::from_le_bytes([bytes[src], bytes[src + 1]]);
    }

    let mut tiles = Vec::with_capacity(tile_count);
    for i in 0..tile_count {
        let src = ABI_TILES_OFFSET + i * TILE_BYTES;
        let mut t = [0u8; TILE_BYTES];
        t.copy_from_slice(&bytes[src..src + TILE_BYTES]);
        tiles.push(t);
    }

    let psg_cmds = bytes[ABI_PSG_OFFSET..ABI_PSG_OFFSET + psg_len].to_vec();

    Some(VdpFrame {
        cram,
        tiles,
        name_table,
        scroll_x,
        scroll_y,
        sat_y,
        sat_xn,
        sprite_count,
        psg_cmds,
    })
}
