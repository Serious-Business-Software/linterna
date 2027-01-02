//! What the picture chip of the Super NES shows in Mode 1: its formats for colours, tiles, maps and sprites, and
//! [`PpuFrame`], a copy of its memories that knows which parts have changed since they were last sent.
//!
//! ### The memories in [`PpuFrame::dma_block_bytes`]
//! - `0x0000..0x0200`: CGRAM (256 little-endian `0bbbbbgggggrrrrr` words)
//! - `0x0200..0x0420`: OAM (512 bytes, then 32 with the ninth bit of X and the size)
//! - `0x0420..0x0C20`: map of BG1 (VRAM word `$3000`)
//! - `0x0C20..0x1420`: map of BG3 (VRAM word `$3800`)
//! - `0x1420..0x1C20`: 128 tiles of BG3, 2 bits a pixel (VRAM word `$2000`)
//! - `0x1C20..0x2C20`: 128 tiles of BG1, 4 bits a pixel (VRAM word `$0000`)
//! - `0x2C20..0x3C20`: 128 tiles of sprites, 4 bits a pixel, 16 in a row (VRAM word `$4000`)

use crate::audio::SpcCommand;
use crate::font::{ASCII_GLYPH_COUNT, glyph_tile_2bpp};
use alloc::vec;
use alloc::vec::Vec;

pub use crate::project::Projector;

/// Visible NTSC Super NES screen width in pixels.
pub const SCREEN_WIDTH: u16 = 256;
/// Visible NTSC Super NES screen height in pixels (224 scanlines).
pub const SCREEN_HEIGHT: u16 = 224;

pub const CGRAM_BYTES: usize = 512;
pub const OAM_BYTES: usize = 544;
pub const TILEMAP_BYTES: usize = 2048;
pub const BG3_CHR_TILES: usize = 128;
pub const BG3_CHR_BYTES: usize = BG3_CHR_TILES * 16;
pub const BG1_CHR_TILES: usize = 128;
pub const BG1_CHR_BYTES: usize = BG1_CHR_TILES * 32;
pub const OBJ_CHR_TILES: usize = 128;
pub const OBJ_CHR_BYTES: usize = OBJ_CHR_TILES * 32;

pub const OFF_CGRAM: usize = 0;
pub const OFF_OAM: usize = OFF_CGRAM + CGRAM_BYTES;
pub const OFF_BG1_MAP: usize = OFF_OAM + OAM_BYTES;
pub const OFF_BG3_MAP: usize = OFF_BG1_MAP + TILEMAP_BYTES;
pub const OFF_BG3_CHR: usize = OFF_BG3_MAP + TILEMAP_BYTES;
pub const OFF_BG1_CHR: usize = OFF_BG3_CHR + BG3_CHR_BYTES;
pub const OFF_OBJ_CHR: usize = OFF_BG1_CHR + BG1_CHR_BYTES;
pub const DMA_BLOCK_BYTES: usize = OFF_OBJ_CHR + OBJ_CHR_BYTES;

/// Off-screen Y coordinate (`224`) that hides both 8x8 and 16x16 sprites without top-scanline wrapping.
pub const OAM_HIDDEN_Y: u8 = 224;

/// Converts 8-bit sRGB `(r, g, b)` to a 15-bit SNES BGR555 word (`0bbbbbgggggrrrrr`).
pub const fn rgb_to_bgr555(r: u8, g: u8, b: u8) -> u16 {
    let r5 = (r >> 3) as u16;
    let g5 = (g >> 3) as u16;
    let b5 = (b >> 3) as u16;
    r5 | (g5 << 5) | (b5 << 10)
}

/// Converts a 15-bit SNES BGR555 word (`0bbbbbgggggrrrrr`) back to 8-bit sRGB `[r, g, b]`.
pub const fn bgr555_to_rgb(word: u16) -> [u8; 3] {
    let r5 = (word & 0x1F) as u8;
    let g5 = ((word >> 5) & 0x1F) as u8;
    let b5 = ((word >> 10) & 0x1F) as u8;
    [
        (r5 << 3) | (r5 >> 2),
        (g5 << 3) | (g5 >> 2),
        (b5 << 3) | (b5 >> 2),
    ]
}

/// Encodes an 8x8 array of 2-bit palette indices (`0..=3`) into a 16-byte SNES 2bpp planar tile.
pub const fn encode_tile_2bpp(pixels: &[u8; 64]) -> [u8; 16] {
    let mut out = [0u8; 16];
    let mut y = 0;
    while y < 8 {
        let mut bp0 = 0u8;
        let mut bp1 = 0u8;
        let mut x = 0;
        while x < 8 {
            let c = pixels[y * 8 + x] & 0x03;
            let bit = 7 - x;
            bp0 |= (c & 1) << bit;
            bp1 |= ((c >> 1) & 1) << bit;
            x += 1;
        }
        out[y * 2] = bp0;
        out[y * 2 + 1] = bp1;
        y += 1;
    }
    out
}

/// Decodes a 16-byte SNES 2bpp planar tile into 64 2-bit palette indices (`0..=3`).
pub const fn decode_tile_2bpp(tile: &[u8; 16]) -> [u8; 64] {
    let mut out = [0u8; 64];
    let mut y = 0;
    while y < 8 {
        let bp0 = tile[y * 2];
        let bp1 = tile[y * 2 + 1];
        let mut x = 0;
        while x < 8 {
            let bit = 7 - x;
            let c0 = (bp0 >> bit) & 1;
            let c1 = (bp1 >> bit) & 1;
            out[y * 8 + x] = c0 | (c1 << 1);
            x += 1;
        }
        y += 1;
    }
    out
}

/// Encodes an 8x8 array of 4-bit palette indices (`0..=15`) into a 32-byte SNES 4bpp planar tile.
pub const fn encode_tile_4bpp(pixels: &[u8; 64]) -> [u8; 32] {
    let mut out = [0u8; 32];
    let mut y = 0;
    while y < 8 {
        let mut bp0 = 0u8;
        let mut bp1 = 0u8;
        let mut bp2 = 0u8;
        let mut bp3 = 0u8;
        let mut x = 0;
        while x < 8 {
            let c = pixels[y * 8 + x] & 0x0F;
            let bit = 7 - x;
            bp0 |= (c & 1) << bit;
            bp1 |= ((c >> 1) & 1) << bit;
            bp2 |= ((c >> 2) & 1) << bit;
            bp3 |= ((c >> 3) & 1) << bit;
            x += 1;
        }
        out[y * 2] = bp0;
        out[y * 2 + 1] = bp1;
        out[16 + y * 2] = bp2;
        out[16 + y * 2 + 1] = bp3;
        y += 1;
    }
    out
}

/// Decodes a 32-byte SNES 4bpp planar tile into 64 4-bit palette indices (`0..=15`).
pub const fn decode_tile_4bpp(tile: &[u8; 32]) -> [u8; 64] {
    let mut out = [0u8; 64];
    let mut y = 0;
    while y < 8 {
        let bp0 = tile[y * 2];
        let bp1 = tile[y * 2 + 1];
        let bp2 = tile[16 + y * 2];
        let bp3 = tile[16 + y * 2 + 1];
        let mut x = 0;
        while x < 8 {
            let bit = 7 - x;
            let c0 = (bp0 >> bit) & 1;
            let c1 = (bp1 >> bit) & 1;
            let c2 = (bp2 >> bit) & 1;
            let c3 = (bp3 >> bit) & 1;
            out[y * 8 + x] = c0 | (c1 << 1) | (c2 << 2) | (c3 << 3);
            x += 1;
        }
        y += 1;
    }
    out
}

/// Decoded entry of one of the 128 SNES hardware sprites in the 544-byte OAM table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OamSprite {
    /// Signed 9-bit X coordinate (`-256..=255`).
    pub x: i16,
    /// 8-bit Y coordinate (`0..=255`; `224..=239` hides sprites cleanly).
    pub y: u8,
    /// 9-bit character tile number (`0..=511`).
    pub tile: u16,
    /// 3-bit sprite palette (`0..=7`, indexing CGRAM `128 + palette * 16`).
    pub palette: u8,
    /// 2-bit priority relative to BG layers (`0..=3`).
    pub priority: u8,
    pub hflip: bool,
    pub vflip: bool,
    /// `false` = small (`8x8`), `true` = large (`16x16` when `OBSEL` size = 0).
    pub large: bool,
}

/// Unpacks sprite `index` (`0..128`) from a 544-byte SNES OAM buffer.
pub fn unpack_oam_entry(oam: &[u8], index: usize) -> OamSprite {
    let idx = index & 127;
    let base = idx * 4;
    let x_low = u16::from(oam[base]);
    let y = oam[base + 1];
    let tile_low = u16::from(oam[base + 2]);
    let attr = oam[base + 3];
    let hi_byte = oam[512 + idx / 4];
    let hi_bits = (hi_byte >> ((idx % 4) * 2)) & 0x03;
    let x_bit8 = u16::from(hi_bits & 1);
    let raw_x = x_low | (x_bit8 << 8);
    let x = if x_bit8 != 0 {
        (raw_x as i16) - 512
    } else {
        raw_x as i16
    };
    OamSprite {
        x,
        y,
        tile: tile_low | (u16::from(attr & 1) << 8),
        palette: (attr >> 1) & 0x07,
        priority: (attr >> 4) & 0x03,
        hflip: (attr & 0x40) != 0,
        vflip: (attr & 0x80) != 0,
        large: (hi_bits & 0x02) != 0,
    }
}

/// Packs a 16-bit SNES BG tilemap entry (`vhopppcc cccccccc`).
pub const fn pack_map_entry(
    tile: u16,
    palette: u8,
    priority: bool,
    hflip: bool,
    vflip: bool,
) -> u16 {
    (tile & 0x03FF)
        | (((palette & 0x07) as u16) << 10)
        | (if priority { 0x2000 } else { 0 })
        | (if hflip { 0x4000 } else { 0 })
        | (if vflip { 0x8000 } else { 0 })
}

/// A part of a memory of the PPU that is sent as one range: where it is in the frame and on the PPU, and its size.
#[derive(Clone, Copy)]
struct Part {
    at: usize,
    bytes: usize,
    /// A VRAM word address, `0x8000` plus a colour, or `0xC000` plus a word of OAM.
    to: u16,
}

/// The parts in the order in which they are sent. A picture that needs more than one pause of the display first gets its
/// tiles, which most often nothing shows yet, then the backgrounds, and last the sprites that show new tiles.
///
/// The first 8 are the rows of sprite tiles. A 16x16 sprite has tiles in two rows, so each is a part.
const OBJ_ROW: usize = 0;
const BG3_CHR: usize = 8;
const BG1_CHR: usize = 9;
const BG1_MAP: usize = 10;
const BG3_MAP: usize = 11;
const CGRAM: usize = 12;
const OAM: usize = 13;
const OBJ_ROW_BYTES: usize = 16 * 32;
const PARTS: [Part; 14] = {
    const fn part(at: usize, bytes: usize, to: u16) -> Part {
        Part { at, bytes, to }
    }
    let mut parts = [part(0, 0, 0); 14];
    let mut row = 0;
    while row < 8 {
        let to = 0x4000 + (row * OBJ_ROW_BYTES / 2) as u16;
        parts[OBJ_ROW + row] = part(OFF_OBJ_CHR + row * OBJ_ROW_BYTES, OBJ_ROW_BYTES, to);
        row += 1;
    }
    parts[BG3_CHR] = part(OFF_BG3_CHR, BG3_CHR_BYTES, 0x2000);
    parts[BG1_CHR] = part(OFF_BG1_CHR, BG1_CHR_BYTES, 0x0000);
    parts[BG1_MAP] = part(OFF_BG1_MAP, TILEMAP_BYTES, 0x3000);
    parts[BG3_MAP] = part(OFF_BG3_MAP, TILEMAP_BYTES, 0x3800);
    parts[CGRAM] = part(OFF_CGRAM, CGRAM_BYTES, 0x8000);
    parts[OAM] = part(OFF_OAM, OAM_BYTES, 0xC000);
    parts
};

/// The block that the cartridge reads after each step: what to send, where the backgrounds are, and what to play. All
/// of it is little-endian words, and `build_snes::kernel::show` has the same numbers.
mod show {
    pub const TRANSFERS: usize = 0;
    pub const SCROLL: usize = 2;
    pub const SOUNDS: usize = 10;
    pub const SAVE: usize = 28;
    pub const LIST: usize = 32;
    pub const BYTES: usize = LIST + 8 * super::PARTS.len();
}

/// The memories of the PPU for one picture in Mode 1, and the block that tells the cartridge what to send of them.
#[derive(Clone)]
pub struct PpuFrame {
    dma: Vec<u8>,
    block: Vec<u8>,
    /// The bytes of each part that have changed, from the first to after the last.
    changed: [[u16; 2]; PARTS.len()],
    /// How many sprites the picture has, and how many the one before had.
    sprites: [usize; 2],
}

impl core::fmt::Debug for PpuFrame {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("PpuFrame")
            .field("bg1_hofs", &self.bg1_hofs())
            .field("bg1_vofs", &self.bg1_vofs())
            .field("sprites", &self.sprites[0])
            .finish()
    }
}

impl Default for PpuFrame {
    fn default() -> Self {
        Self::new()
    }
}

impl PpuFrame {
    /// A black picture, with the font in the tiles of BG3. All of it has yet to be sent.
    pub fn new() -> PpuFrame {
        let mut frame = PpuFrame {
            dma: vec![0u8; DMA_BLOCK_BYTES],
            block: vec![0u8; show::BYTES],
            changed: [[0, 0]; PARTS.len()],
            sprites: [0, 0],
        };
        for i in 0..ASCII_GLYPH_COUNT {
            let at = OFF_BG3_CHR + i * 16;
            frame.dma[at..at + 16].copy_from_slice(&glyph_tile_2bpp((0x20 + i) as u8));
        }
        for i in 0..128 {
            frame.dma[OFF_OAM + i * 4 + 1] = OAM_HIDDEN_Y;
        }
        for (part, changed) in PARTS.iter().zip(&mut frame.changed) {
            *changed = [0, part.bytes as u16];
        }
        frame
    }

    /// All the memories, one after the other.
    pub fn dma_block_bytes(&self) -> &[u8] {
        &self.dma
    }

    fn change(&mut self, part: usize, from: usize, to: usize) {
        let [first, end] = &mut self.changed[part];
        if *end == 0 {
            (*first, *end) = (from as u16, to as u16);
        } else {
            *first = (*first).min(from as u16);
            *end = (*end).max(to as u16);
        }
    }

    fn word(&self, at: usize) -> u16 {
        u16::from_le_bytes([self.dma[at], self.dma[at + 1]])
    }

    /// Stores a word of a part unless it is there already.
    fn set_word(&mut self, part: usize, offset: usize, value: u16) {
        let at = PARTS[part].at + offset;
        if self.word(at) != value {
            self.dma[at..at + 2].copy_from_slice(&value.to_le_bytes());
            self.change(part, offset, offset + 2);
        }
    }

    /// Writes the list of what has changed into the block and starts a new one. True when there is anything to send.
    pub(crate) fn list_changes(&mut self) -> bool {
        let mut count = 0;
        for (part, changed) in PARTS.iter().zip(&mut self.changed) {
            let [first, end] = core::mem::take(changed);
            if end == 0 {
                continue;
            }
            let from = self.dma.as_ptr() as usize as u32 + part.at as u32 + u32::from(first);
            let at = show::LIST + 8 * count;
            self.block[at..at + 4].copy_from_slice(&from.to_le_bytes());
            self.block[at + 4..at + 6].copy_from_slice(&(part.to + first / 2).to_le_bytes());
            self.block[at + 6..at + 8].copy_from_slice(&(end - first).to_le_bytes());
            count += 1;
        }
        self.block[show::TRANSFERS] = count as u8;
        count > 0
    }

    /// The block that the cartridge reads, whose address stays the same.
    pub fn show_block(&self) -> &[u8] {
        &self.block
    }

    /// Queues up to four sound commands for the cartridge to send.
    pub fn set_spc_commands(&mut self, cmds: &[SpcCommand]) {
        self.block[show::SOUNDS] = cmds.len().min(4) as u8;
        for (i, cmd) in cmds.iter().take(4).enumerate() {
            let at = show::SOUNDS + 2 + i * 4;
            self.block[at..at + 4].copy_from_slice(&cmd.to_ports());
        }
    }

    /// Tells the cartridge whether to write the saves to the memory that the battery keeps.
    pub(crate) fn set_save(&mut self, save: bool) {
        self.block[show::SAVE] = u8::from(save);
    }

    pub fn cgram_bytes(&self) -> &[u8] {
        &self.dma[OFF_CGRAM..OFF_CGRAM + CGRAM_BYTES]
    }

    pub fn cgram(&self, index: usize) -> u16 {
        self.word(OFF_CGRAM + (index & 255) * 2)
    }

    pub fn set_cgram(&mut self, index: usize, bgr555: u16) {
        self.set_word(CGRAM, (index & 255) * 2, bgr555);
    }

    pub fn oam_bytes(&self) -> &[u8] {
        &self.dma[OFF_OAM..OFF_OAM + OAM_BYTES]
    }

    #[allow(clippy::too_many_arguments)]
    pub fn set_oam(
        &mut self,
        index: usize,
        x: i16,
        y: u8,
        tile: u16,
        palette: u8,
        priority: u8,
        hflip: bool,
        vflip: bool,
        large: bool,
    ) {
        let attributes = (tile & 0x1FF)
            | (u16::from(palette & 7) << 9)
            | (u16::from(priority & 3) << 12)
            | (u16::from(hflip) << 14)
            | (u16::from(vflip) << 15);
        if index < 128 {
            self.set_sprite(index as u8, x as u16, y, attributes, large);
        }
    }

    /// Sets sprite `index`, which is less than 128 and whose second word in OAM is `attributes`.
    pub(crate) fn set_sprite(&mut self, index: u8, x: u16, y: u8, attributes: u16, large: bool) {
        /// Two bits for each of four sprites: both, the ninth of X, and the size.
        static HIGH: [[u8; 3]; 4] = [[3, 1, 2], [12, 4, 8], [48, 16, 32], [192, 64, 128]];
        let index = usize::from(index & 127);
        let left = x as u8;
        let [first, second] = attributes.to_le_bytes();
        let oam = &mut self.dma[OFF_OAM..OFF_OAM + OAM_BYTES];
        oam[index * 4..index * 4 + 4].copy_from_slice(&[left, y, first, second]);
        let [mask, over, large_bit] = &HIGH[index & 3];
        let high = &mut oam[512 + index / 4];
        *high &= !mask;
        if x & 0x100 != 0 {
            *high |= over;
        }
        if large {
            *high |= large_bit;
        }
        self.changed[OAM] = [0, OAM_BYTES as u16];
    }

    /// Hides what the picture before this one had more than the `count` sprites of this one. Both have the last ones.
    pub(crate) fn end_sprites(&mut self, count: usize) {
        self.sprites = [count, self.sprites[0]];
        for i in count..self.sprites[1] {
            self.dma[OFF_OAM + (127 - i) * 4 + 1] = OAM_HIDDEN_Y;
            self.changed[OAM] = [0, OAM_BYTES as u16];
        }
    }

    pub fn bg1_entry(&self, tx: usize, ty: usize) -> u16 {
        self.word(OFF_BG1_MAP + ((ty & 31) * 32 + (tx & 31)) * 2)
    }

    pub fn set_bg1_entry(&mut self, tx: usize, ty: usize, entry: u16) {
        self.set_word(BG1_MAP, ((ty & 31) * 32 + (tx & 31)) * 2, entry);
    }

    pub fn bg3_entry(&self, tx: usize, ty: usize) -> u16 {
        self.word(OFF_BG3_MAP + ((ty & 31) * 32 + (tx & 31)) * 2)
    }

    pub fn set_bg3_entry(&mut self, tx: usize, ty: usize, entry: u16) {
        self.set_word(BG3_MAP, ((ty & 31) * 32 + (tx & 31)) * 2, entry);
    }

    fn tile<const N: usize>(&self, at: usize, index: usize, count: usize) -> [u8; N] {
        let mut out = [0u8; N];
        if index < count {
            out.copy_from_slice(&self.dma[at + index * N..at + index * N + N]);
        }
        out
    }

    pub fn bg1_tile(&self, index: usize) -> [u8; 32] {
        self.tile(OFF_BG1_CHR, index, BG1_CHR_TILES)
    }

    /// Changes a tile of BG1 in place.
    pub(crate) fn edit_bg1_tile(&mut self, index: usize) -> &mut [u8] {
        let at = (index % BG1_CHR_TILES) * 32;
        self.change(BG1_CHR, at, at + 32);
        &mut self.dma[OFF_BG1_CHR + at..OFF_BG1_CHR + at + 32]
    }

    pub fn set_bg1_tile(&mut self, index: usize, tile: &[u8; 32]) {
        if index < BG1_CHR_TILES {
            self.edit_bg1_tile(index).copy_from_slice(tile);
        }
    }

    pub fn bg3_tile(&self, index: usize) -> [u8; 16] {
        self.tile(OFF_BG3_CHR, index, BG3_CHR_TILES)
    }

    pub fn obj_tile(&self, index: usize) -> [u8; 32] {
        self.tile(OFF_OBJ_CHR, index, OBJ_CHR_TILES)
    }

    pub fn set_obj_tile(&mut self, index: usize, tile: &[u8; 32]) {
        if index < OBJ_CHR_TILES {
            let (row, at) = (index / 16, (index % 16) * 32);
            self.change(OBJ_ROW + row, at, at + 32);
            let from = OFF_OBJ_CHR + index * 32;
            self.dma[from..from + 32].copy_from_slice(tile);
        }
    }

    fn scroll(&self, i: usize) -> u16 {
        let at = show::SCROLL + 2 * i;
        u16::from_le_bytes([self.block[at], self.block[at + 1]])
    }

    fn set_scroll(&mut self, i: usize, v: u16) {
        let at = show::SCROLL + 2 * i;
        self.block[at..at + 2].copy_from_slice(&(v & 0x03FF).to_le_bytes());
    }

    pub fn bg1_hofs(&self) -> u16 {
        self.scroll(0)
    }

    pub fn set_bg1_hofs(&mut self, v: u16) {
        self.set_scroll(0, v);
    }

    pub fn bg1_vofs(&self) -> u16 {
        self.scroll(1)
    }

    pub fn set_bg1_vofs(&mut self, v: u16) {
        self.set_scroll(1, v);
    }

    pub fn bg3_hofs(&self) -> u16 {
        self.scroll(2)
    }

    pub fn bg3_vofs(&self) -> u16 {
        self.scroll(3)
    }
}
