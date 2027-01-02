//! Authentic Super NES S-PPU Mode 1 (`BGMODE = $09`) hardware frame layout and [`DrawList`] projector.
//!
//! ### Fixed VBlank DMA Staging Layout (`PpuFrame::dma_block_bytes`, `0x3C40` = 15,424 bytes)
//! - `0x0000..0x0200` (`512` B): `CGRAM` (256 little-endian 15-bit `0bbbbbgggggrrrrr` words)
//! - `0x0200..0x0420` (`544` B): `OAM` (512-byte low table + 32-byte packed high table)
//! - `0x0420..0x0C20` (`2048` B): `BG1` `32x32` 16-bit tilemap (VRAM word `$3000`)
//! - `0x0C20..0x1420` (`2048` B): `BG3` `32x32` 16-bit tilemap (VRAM word `$3800`, HUD priority bit set)
//! - `0x1420..0x1C20` (`2048` B): `BG3` 2bpp planar tiles (`128 x 16` B, VRAM word `$2000`)
//! - `0x1C20..0x2C20` (`4096` B): `BG1` 4bpp planar tiles (`128 x 32` B, VRAM word `$0000`)
//! - `0x2C20..0x3C20` (`4096` B): `OBJ` 4bpp planar tiles (`128 x 32` B, VRAM word `$4000`, 16-tile rows)
//! - `0x3C20..0x3C40` (`32` B): Scroll registers, dirty flags, transfer byte counts, and 4 SPC700 command packets

use crate::audio::SpcCommand;
use crate::font::{ASCII_GLYPH_COUNT, glyph_tile_2bpp};
use crate::png::{DecodedImage, decode_atlas_page};
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use fixed::{CHUNK_SHIFT, Fx, Vec2Fx, WorldPos};
use game::text::Align;
use game::{Color, DrawItem, DrawList, FillShape, Rgba, SourceRect, Space, SpriteId, View};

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

pub const OFF_CGRAM: usize = 0x0000;
pub const OFF_OAM: usize = 0x0200;
pub const OFF_BG1_MAP: usize = 0x0420;
pub const OFF_BG3_MAP: usize = 0x0C20;
pub const OFF_BG3_CHR: usize = 0x1420;
pub const OFF_BG1_CHR: usize = 0x1C20;
pub const OFF_OBJ_CHR: usize = 0x2C20;
pub const OFF_CTRL: usize = 0x3C20;
pub const DMA_BLOCK_BYTES: usize = 0x3C40;

pub const DIRTY_TABLES: u16 = 1 << 0;
pub const DIRTY_BG1_CHR: u16 = 1 << 1;
pub const DIRTY_BG3_CHR: u16 = 1 << 2;
pub const DIRTY_OBJ_CHR: u16 = 1 << 3;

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

/// Contiguous, DMA-ready Super NES S-PPU Mode 1 hardware frame.
#[derive(Clone)]
pub struct PpuFrame {
    dma: Vec<u8>,
}

impl core::fmt::Debug for PpuFrame {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("PpuFrame")
            .field("bg1_hofs", &self.bg1_hofs())
            .field("bg1_vofs", &self.bg1_vofs())
            .field("dirty_flags", &self.dirty_flags())
            .finish()
    }
}

impl Default for PpuFrame {
    fn default() -> Self {
        Self::new()
    }
}

impl PpuFrame {
    /// Creates an initialized Mode 1 `PpuFrame` preloaded with the 96-glyph 2bpp ASCII HUD font on BG3.
    pub fn new() -> PpuFrame {
        let mut frame = PpuFrame {
            dma: vec![0u8; DMA_BLOCK_BYTES],
        };
        frame.load_builtin_font();
        frame.clear_oam();
        frame.init_hud_palettes();
        frame.set_dirty_flags(DIRTY_TABLES | DIRTY_BG1_CHR | DIRTY_BG3_CHR | DIRTY_OBJ_CHR);
        frame
    }

    fn load_builtin_font(&mut self) {
        for i in 0..ASCII_GLYPH_COUNT {
            let tile = glyph_tile_2bpp((0x20 + i) as u8);
            let at = OFF_BG3_CHR + i * 16;
            self.dma[at..at + 16].copy_from_slice(&tile);
        }
    }

    fn init_hud_palettes(&mut self) {
        // BG3 2bpp uses palettes 0..7 -> CGRAM 0..31 (4 entries per palette: 0=transparent, 1=fg, 2=shadow, 3=accent).
        // BG1 4bpp uses palettes 2..7 -> CGRAM 32..127 so BG3 and BG1 palettes never collide!
        let hud_colors: [[u8; 3]; 8] = [
            [255, 255, 255], // Pal 0: White
            [245, 220, 70],  // Pal 1: Yellow
            [60, 210, 230],  // Pal 2: Cyan
            [70, 200, 90],   // Pal 3: Green
            [230, 60, 60],   // Pal 4: Red
            [245, 150, 50],  // Pal 5: Orange
            [160, 160, 172], // Pal 6: Gray
            [240, 130, 190], // Pal 7: Pink
        ];
        let shadow = rgb_to_bgr555(12, 12, 20);
        for (p, &[r, g, b]) in hud_colors.iter().enumerate() {
            self.set_cgram(p * 4 + 1, rgb_to_bgr555(r, g, b));
            self.set_cgram(p * 4 + 2, shadow);
        }
    }

    /// Resets all 128 OAM entries off-screen (`Y = 224`, `X = 0`).
    pub fn clear_oam(&mut self) {
        self.dma[OFF_OAM..OFF_OAM + OAM_BYTES].fill(0);
        for i in 0..128 {
            self.dma[OFF_OAM + i * 4 + 1] = OAM_HIDDEN_Y;
        }
    }

    /// Raw contiguous `DMA_BLOCK_BYTES` slice for 65C816 General DMA transfers.
    pub fn dma_block_bytes(&self) -> &[u8] {
        &self.dma
    }

    /// Raw pointer to the start of the contiguous DMA block in linear memory.
    pub fn dma_block_ptr(&self) -> *const u8 {
        self.dma.as_ptr()
    }

    pub fn cgram_bytes(&self) -> &[u8] {
        &self.dma[OFF_CGRAM..OFF_CGRAM + CGRAM_BYTES]
    }

    pub fn cgram(&self, index: usize) -> u16 {
        let at = OFF_CGRAM + (index & 255) * 2;
        u16::from_le_bytes([self.dma[at], self.dma[at + 1]])
    }

    pub fn set_cgram(&mut self, index: usize, bgr555: u16) {
        let at = OFF_CGRAM + (index & 255) * 2;
        self.dma[at..at + 2].copy_from_slice(&bgr555.to_le_bytes());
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
        if index >= 128 {
            return;
        }
        let raw_x = (x as i32) & 0x01FF;
        let base = OFF_OAM + index * 4;
        self.dma[base] = (raw_x & 0xFF) as u8;
        self.dma[base + 1] = y;
        self.dma[base + 2] = (tile & 0xFF) as u8;
        self.dma[base + 3] = ((tile >> 8) as u8 & 1)
            | ((palette & 0x07) << 1)
            | ((priority & 0x03) << 4)
            | (if hflip { 0x40 } else { 0 })
            | (if vflip { 0x80 } else { 0 });

        let hi_idx = OFF_OAM + 512 + index / 4;
        let shift = (index % 4) * 2;
        let bits = (((raw_x >> 8) as u8) & 1) | (if large { 2 } else { 0 });
        self.dma[hi_idx] = (self.dma[hi_idx] & !(0x03 << shift)) | (bits << shift);
    }

    pub fn bg1_entry(&self, tx: usize, ty: usize) -> u16 {
        let at = OFF_BG1_MAP + ((ty & 31) * 32 + (tx & 31)) * 2;
        u16::from_le_bytes([self.dma[at], self.dma[at + 1]])
    }

    pub fn set_bg1_entry(&mut self, tx: usize, ty: usize, entry: u16) {
        let at = OFF_BG1_MAP + ((ty & 31) * 32 + (tx & 31)) * 2;
        self.dma[at..at + 2].copy_from_slice(&entry.to_le_bytes());
    }

    pub fn bg3_entry(&self, tx: usize, ty: usize) -> u16 {
        let at = OFF_BG3_MAP + ((ty & 31) * 32 + (tx & 31)) * 2;
        u16::from_le_bytes([self.dma[at], self.dma[at + 1]])
    }

    pub fn set_bg3_entry(&mut self, tx: usize, ty: usize, entry: u16) {
        let at = OFF_BG3_MAP + ((ty & 31) * 32 + (tx & 31)) * 2;
        self.dma[at..at + 2].copy_from_slice(&entry.to_le_bytes());
    }

    pub fn bg1_tile(&self, index: usize) -> [u8; 32] {
        let mut out = [0u8; 32];
        if index < BG1_CHR_TILES {
            let at = OFF_BG1_CHR + index * 32;
            out.copy_from_slice(&self.dma[at..at + 32]);
        }
        out
    }

    pub fn set_bg1_tile(&mut self, index: usize, tile: &[u8; 32]) {
        if index < BG1_CHR_TILES {
            let at = OFF_BG1_CHR + index * 32;
            self.dma[at..at + 32].copy_from_slice(tile);
        }
    }

    pub fn bg3_tile(&self, index: usize) -> [u8; 16] {
        let mut out = [0u8; 16];
        if index < BG3_CHR_TILES {
            let at = OFF_BG3_CHR + index * 16;
            out.copy_from_slice(&self.dma[at..at + 16]);
        }
        out
    }

    pub fn obj_tile(&self, index: usize) -> [u8; 32] {
        let mut out = [0u8; 32];
        if index < OBJ_CHR_TILES {
            let at = OFF_OBJ_CHR + index * 32;
            out.copy_from_slice(&self.dma[at..at + 32]);
        }
        out
    }

    pub fn set_obj_tile(&mut self, index: usize, tile: &[u8; 32]) {
        if index < OBJ_CHR_TILES {
            let at = OFF_OBJ_CHR + index * 32;
            self.dma[at..at + 32].copy_from_slice(tile);
        }
    }

    pub fn bg1_hofs(&self) -> u16 {
        u16::from_le_bytes([self.dma[OFF_CTRL], self.dma[OFF_CTRL + 1]])
    }

    pub fn set_bg1_hofs(&mut self, v: u16) {
        self.dma[OFF_CTRL..OFF_CTRL + 2].copy_from_slice(&(v & 0x03FF).to_le_bytes());
    }

    pub fn bg1_vofs(&self) -> u16 {
        u16::from_le_bytes([self.dma[OFF_CTRL + 2], self.dma[OFF_CTRL + 3]])
    }

    pub fn set_bg1_vofs(&mut self, v: u16) {
        self.dma[OFF_CTRL + 2..OFF_CTRL + 4].copy_from_slice(&(v & 0x03FF).to_le_bytes());
    }

    pub fn bg3_hofs(&self) -> u16 {
        u16::from_le_bytes([self.dma[OFF_CTRL + 4], self.dma[OFF_CTRL + 5]])
    }

    pub fn bg3_vofs(&self) -> u16 {
        u16::from_le_bytes([self.dma[OFF_CTRL + 6], self.dma[OFF_CTRL + 7]])
    }

    pub fn dirty_flags(&self) -> u16 {
        u16::from_le_bytes([self.dma[OFF_CTRL + 8], self.dma[OFF_CTRL + 9]])
    }

    pub fn set_dirty_flags(&mut self, flags: u16) {
        self.dma[OFF_CTRL + 8..OFF_CTRL + 10].copy_from_slice(&flags.to_le_bytes());
    }

    pub fn set_bg1_chr_bytes(&mut self, bytes: u16) {
        self.dma[OFF_CTRL + 10..OFF_CTRL + 12].copy_from_slice(&bytes.to_le_bytes());
    }

    pub fn set_obj_chr_bytes(&mut self, bytes: u16) {
        self.dma[OFF_CTRL + 12..OFF_CTRL + 14].copy_from_slice(&bytes.to_le_bytes());
    }

    /// Queues up to 4 SPC700 audio commands in the DMA control tail (`0x3C2E..0x3C40`) for the VBlank NMI ISR.
    pub fn set_spc_commands(&mut self, cmds: &[SpcCommand]) {
        let count = cmds.len().min(4);
        self.dma[OFF_CTRL + 14] = count as u8;
        self.dma[OFF_CTRL + 16..OFF_CTRL + 32].fill(0);
        for (i, cmd) in cmds.iter().take(4).enumerate() {
            let at = OFF_CTRL + 16 + i * 4;
            self.dma[at..at + 4].copy_from_slice(&cmd.to_ports());
        }
    }
}

struct CachedPage {
    ptr: usize,
    image: DecodedImage,
}

type LargeObjKey = (usize, u16, u16, bool, bool, Rgba, Option<Rgba>);

/// Converts Linterna [`DrawList`] scenes into authentic Super NES S-PPU Mode 1 [`PpuFrame`] buffers.
pub struct Projector {
    virtual_screen: [u16; 2],
    frame: PpuFrame,
    bg1_cells: [u16; 32 * 28],
    bg1_partials: Vec<[u16; 64]>,
    pages: Vec<CachedPage>,
}

impl Projector {
    pub fn new(virtual_screen: [u16; 2]) -> Projector {
        let w = virtual_screen[0].max(1);
        let h = virtual_screen[1].max(1);
        Projector {
            virtual_screen: [w, h],
            frame: PpuFrame::new(),
            bg1_cells: [0u16; 32 * 28],
            bg1_partials: Vec::new(),
            pages: Vec::new(),
        }
    }

    pub fn frame(&self) -> &PpuFrame {
        &self.frame
    }

    pub fn frame_mut(&mut self) -> &mut PpuFrame {
        &mut self.frame
    }

    /// Projects `list` into the internal [`PpuFrame`] and returns a reference to it.
    pub fn project(
        &mut self,
        list: &DrawList,
        view: &View,
        background: Option<Color>,
    ) -> &PpuFrame {
        // 1. Reset per-frame maps, OAM, and sparse BG1 tile cells.
        self.frame.dma[OFF_BG1_MAP..OFF_BG1_MAP + TILEMAP_BYTES].fill(0);
        self.frame.dma[OFF_BG3_MAP..OFF_BG3_MAP + TILEMAP_BYTES].fill(0);
        self.frame.clear_oam();
        self.frame.set_bg1_hofs(0);
        self.frame.set_bg1_vofs(0);
        self.bg1_cells.fill(0);
        self.bg1_partials.clear();

        let backdrop = background
            .map(|c| {
                let [r, g, b] = c.srgb();
                rgb_to_bgr555(r, g, b)
            })
            .unwrap_or_else(|| rgb_to_bgr555(10, 10, 16));
        self.frame.set_cgram(0, backdrop);
        self.frame.init_hud_palettes();

        // 2. Order items by (Space, layer, list_index), matching Linterna draw order.
        let items = list.items();
        let mut order: Vec<(Space, i8, usize)> = Vec::with_capacity(items.len());
        for (idx, (_, _, item)) in items.iter().enumerate() {
            order.push((list.space(idx), item_layer(item), idx));
        }
        order.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));

        // Palette allocators:
        // - BG1 4bpp palettes 2..7 -> up to 6 palettes x 15 opaque colors = 90 colors in CGRAM 32..127.
        // - OBJ 4bpp palettes 0..7 -> 8 palettes in CGRAM 128..255.
        let mut obj_palettes: Vec<Vec<u16>> = Vec::new();
        let mut oam_slot: usize = 0;
        // OBJ 4bpp tile grid is 16 columns x 8 rows = 128 tiles (4 rows of 8 16x16 blocks = 32 16x16 slots or 128 8x8 slots).
        let mut obj_used = [false; OBJ_CHR_TILES];
        let mut obj_cache: Vec<([u8; 32], u16)> = Vec::new();
        let mut large_obj_cache: Vec<(LargeObjKey, u16, u8)> = Vec::new();
        let mut max_obj_tile_used: usize = 0;

        for (space, layer, idx) in order {
            let item = &items[idx].2;
            let flash = list.flash(idx);
            match item {
                DrawItem::Text {
                    pos,
                    text,
                    color,
                    align,
                    max_width,
                    ..
                }
                | DrawItem::StyledText {
                    pos,
                    text,
                    color,
                    align,
                    max_width,
                    ..
                } => {
                    if matches!(color, Color::Clear) || color.rgba().a == 0 {
                        continue;
                    }
                    let [px, py] = self.map_point(space, view, pos);
                    let max_w = max_width.map(|mw| self.map_len(space, view, mw));
                    draw_hud_text(&mut self.frame, text, px, py, *color, *align, max_w);
                }
                DrawItem::Number {
                    pos, value, color, ..
                } => {
                    if matches!(color, Color::Clear) || color.rgba().a == 0 {
                        continue;
                    }
                    let [px, py] = self.map_point(space, view, pos);
                    let digits = format_u32(*value);
                    draw_hud_text(
                        &mut self.frame,
                        &digits,
                        px,
                        py - 4,
                        *color,
                        Align::Center,
                        None,
                    );
                }
                DrawItem::Fill {
                    center,
                    half,
                    shape,
                    color,
                    ..
                } => {
                    if color.a == 0 {
                        continue;
                    }
                    let [x0, y0, x1, y1] = self.map_box(space, view, center, *half);
                    let (w, h) = (x1 - x0, y1 - y0);
                    if w <= 0 || h <= 0 {
                        continue;
                    }
                    let bgr = rgb_to_bgr555(color.r, color.g, color.b);
                    let use_bg1 = *shape == FillShape::Rect
                        && (layer < 0 || w > 16 || h > 16 || oam_slot >= 120);
                    if use_bg1 {
                        fill_bg1_rect(
                            &mut self.bg1_cells,
                            &mut self.bg1_partials,
                            [x0, y0, x1, y1],
                            bgr,
                        );
                    } else {
                        emit_shape_oam(
                            &mut self.frame,
                            &mut oam_slot,
                            &mut obj_used,
                            &mut obj_cache,
                            &mut max_obj_tile_used,
                            &mut obj_palettes,
                            [x0, y0, x1, y1],
                            *shape,
                            bgr,
                        );
                    }
                }
                DrawItem::Rect {
                    center,
                    half,
                    color,
                } => {
                    let c = color.rgba();
                    if c.a == 0 {
                        continue;
                    }
                    let [x0, y0, x1, y1] = self.map_box(space, view, center, *half);
                    let (w, h) = (x1 - x0, y1 - y0);
                    if w <= 0 || h <= 0 {
                        continue;
                    }
                    let bgr = rgb_to_bgr555(c.r, c.g, c.b);
                    if w > 16 || h > 16 || oam_slot >= 120 {
                        fill_bg1_rect(
                            &mut self.bg1_cells,
                            &mut self.bg1_partials,
                            [x0, y0, x1, y1],
                            bgr,
                        );
                    } else {
                        emit_shape_oam(
                            &mut self.frame,
                            &mut oam_slot,
                            &mut obj_used,
                            &mut obj_cache,
                            &mut max_obj_tile_used,
                            &mut obj_palettes,
                            [x0, y0, x1, y1],
                            FillShape::Rect,
                            bgr,
                        );
                    }
                }
                DrawItem::RectEx {
                    center,
                    half,
                    scale,
                    color,
                    ..
                } => {
                    let c = color.rgba();
                    if c.a == 0 {
                        continue;
                    }
                    let scaled = Vec2Fx::new(half.x.mul(scale.x).abs(), half.y.mul(scale.y).abs());
                    let [x0, y0, x1, y1] = self.map_box(space, view, center, scaled);
                    let (w, h) = (x1 - x0, y1 - y0);
                    if w <= 0 || h <= 0 {
                        continue;
                    }
                    let bgr = rgb_to_bgr555(c.r, c.g, c.b);
                    if w > 16 || h > 16 || oam_slot >= 120 {
                        fill_bg1_rect(
                            &mut self.bg1_cells,
                            &mut self.bg1_partials,
                            [x0, y0, x1, y1],
                            bgr,
                        );
                    } else {
                        emit_shape_oam(
                            &mut self.frame,
                            &mut oam_slot,
                            &mut obj_used,
                            &mut obj_cache,
                            &mut max_obj_tile_used,
                            &mut obj_palettes,
                            [x0, y0, x1, y1],
                            FillShape::Rect,
                            bgr,
                        );
                    }
                }
                DrawItem::Circle {
                    center,
                    radius,
                    color,
                } => {
                    let c = color.rgba();
                    if c.a == 0 {
                        continue;
                    }
                    let r = radius.abs();
                    let [x0, y0, x1, y1] = self.map_box(space, view, center, Vec2Fx::new(r, r));
                    let (w, h) = (x1 - x0, y1 - y0);
                    if w <= 0 || h <= 0 {
                        continue;
                    }
                    let bgr = rgb_to_bgr555(c.r, c.g, c.b);
                    if w <= 16 && h <= 16 && oam_slot < 128 {
                        emit_shape_oam(
                            &mut self.frame,
                            &mut oam_slot,
                            &mut obj_used,
                            &mut obj_cache,
                            &mut max_obj_tile_used,
                            &mut obj_palettes,
                            [x0, y0, x1, y1],
                            FillShape::Ellipse,
                            bgr,
                        );
                    } else {
                        fill_bg1_ellipse(
                            &mut self.bg1_cells,
                            &mut self.bg1_partials,
                            [x0, y0, x1, y1],
                            bgr,
                        );
                    }
                }
                DrawItem::Sprite {
                    center,
                    half,
                    sprite,
                    frame: anim_frame,
                    flip_x,
                    tint,
                    ..
                } => {
                    let box_px = self.map_box(space, view, center, *half);
                    self.emit_sprite_item(
                        box_px,
                        *sprite,
                        *anim_frame,
                        None,
                        *flip_x,
                        false,
                        tint.rgba(),
                        flash,
                        &mut oam_slot,
                        &mut obj_used,
                        &mut obj_cache,
                        &mut large_obj_cache,
                        &mut max_obj_tile_used,
                        &mut obj_palettes,
                    );
                }
                DrawItem::SpriteRect {
                    center,
                    half,
                    sprite,
                    frame: anim_frame,
                    source,
                    flip_x,
                    tint,
                    ..
                } => {
                    let box_px = self.map_box(space, view, center, *half);
                    self.emit_sprite_item(
                        box_px,
                        *sprite,
                        *anim_frame,
                        Some(*source),
                        *flip_x,
                        false,
                        tint.rgba(),
                        flash,
                        &mut oam_slot,
                        &mut obj_used,
                        &mut obj_cache,
                        &mut large_obj_cache,
                        &mut max_obj_tile_used,
                        &mut obj_palettes,
                    );
                }
                DrawItem::SpriteEx {
                    center,
                    half,
                    scale,
                    sprite,
                    frame: anim_frame,
                    flip_x,
                    flip_y,
                    tint,
                    ..
                } => {
                    let scaled = Vec2Fx::new(half.x.mul(scale.x).abs(), half.y.mul(scale.y).abs());
                    let box_px = self.map_box(space, view, center, scaled);
                    self.emit_sprite_item(
                        box_px,
                        *sprite,
                        *anim_frame,
                        None,
                        *flip_x,
                        *flip_y,
                        tint.rgba(),
                        flash,
                        &mut oam_slot,
                        &mut obj_used,
                        &mut obj_cache,
                        &mut large_obj_cache,
                        &mut max_obj_tile_used,
                        &mut obj_palettes,
                    );
                }
                _ => {}
            }
        }

        // Write OBJ palettes into CGRAM 128..255.
        for (p_idx, colors) in obj_palettes.iter().enumerate().take(8) {
            for (c_idx, &bgr) in colors.iter().enumerate().take(15) {
                self.frame.set_cgram(128 + p_idx * 16 + 1 + c_idx, bgr);
            }
        }

        // 3. Encode sparse BG1 cells into deduplicated 4bpp planar tiles + 32x28 BG1 tilemap + palettes 2..7!
        let bg1_tiles_used = encode_bg1_layer(&mut self.frame, &self.bg1_cells, &self.bg1_partials);
        self.frame.set_bg1_chr_bytes((bg1_tiles_used * 32) as u16);
        self.frame
            .set_obj_chr_bytes((max_obj_tile_used * 32) as u16);
        self.frame
            .set_dirty_flags(DIRTY_TABLES | DIRTY_BG1_CHR | DIRTY_OBJ_CHR);

        &self.frame
    }

    fn map_point(&self, space: Space, view: &View, pos: &WorldPos) -> [i32; 2] {
        match space {
            Space::Screen => {
                let p = pos.rebase();
                let x_raw = (i64::from(p.chunk[0]) << CHUNK_SHIFT) + i64::from(p.local[0].raw());
                let y_raw = (i64::from(p.chunk[1]) << CHUNK_SHIFT) + i64::from(p.local[1].raw());
                let denom_x = 65536 * i64::from(self.virtual_screen[0]);
                let denom_y = 65536 * i64::from(self.virtual_screen[1]);
                let sx = (x_raw * i64::from(SCREEN_WIDTH) + denom_x / 2).div_euclid(denom_x) as i32;
                let sy =
                    (y_raw * i64::from(SCREEN_HEIGHT) + denom_y / 2).div_euclid(denom_y) as i32;
                [sx, sy]
            }
            Space::World => {
                let delta = view.center.delta_to(*pos);
                let hh = i64::from(view.half_height.raw().max(1));
                let dx = (i64::from(delta.x.raw()) * i64::from(SCREEN_HEIGHT / 2) + hh / 2)
                    .div_euclid(hh);
                let dy = (i64::from(delta.y.raw()) * i64::from(SCREEN_HEIGHT / 2) + hh / 2)
                    .div_euclid(hh);
                [
                    i32::from(SCREEN_WIDTH / 2) + (dx as i32),
                    i32::from(SCREEN_HEIGHT / 2) - (dy as i32),
                ]
            }
        }
    }

    fn map_len(&self, space: Space, view: &View, len: Fx) -> i32 {
        match space {
            Space::Screen => {
                ((i64::from(len.raw()) * i64::from(SCREEN_WIDTH)
                    + 32768 * i64::from(self.virtual_screen[0]))
                    / (65536 * i64::from(self.virtual_screen[0]))) as i32
            }
            Space::World => {
                let hh = i64::from(view.half_height.raw().max(1));
                ((i64::from(len.raw()) * i64::from(SCREEN_HEIGHT / 2)) / hh) as i32
            }
        }
    }

    fn map_box(&self, space: Space, view: &View, center: &WorldPos, half: Vec2Fx) -> [i32; 4] {
        match space {
            Space::Screen => {
                let left = self.map_point(
                    space,
                    view,
                    &center.offset(Vec2Fx::new(half.x.neg(), half.y.neg())),
                );
                let right = self.map_point(space, view, &center.offset(half));
                [left[0], left[1], right[0], right[1]]
            }
            Space::World => {
                let tl = self.map_point(
                    space,
                    view,
                    &center.offset(Vec2Fx::new(half.x.neg(), half.y)),
                );
                let br = self.map_point(
                    space,
                    view,
                    &center.offset(Vec2Fx::new(half.x, half.y.neg())),
                );
                [tl[0], tl[1], br[0], br[1]]
            }
        }
    }

    fn decode_page(&mut self, bytes: &'static [u8]) -> Option<usize> {
        let key = bytes.as_ptr() as usize;
        if let Some(idx) = self.pages.iter().position(|p| p.ptr == key) {
            return Some(idx);
        }
        let image = decode_atlas_page(bytes)?;
        self.pages.push(CachedPage { ptr: key, image });
        Some(self.pages.len() - 1)
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_sprite_item(
        &mut self,
        [x0, y0, x1, y1]: [i32; 4],
        sprite: SpriteId,
        anim_frame: u16,
        source: Option<SourceRect>,
        flip_x: bool,
        flip_y: bool,
        tint: Rgba,
        flash: Option<Rgba>,
        oam_slot: &mut usize,
        obj_used: &mut [bool; OBJ_CHR_TILES],
        obj_cache: &mut Vec<([u8; 32], u16)>,
        large_obj_cache: &mut Vec<(LargeObjKey, u16, u8)>,
        max_obj_tile_used: &mut usize,
        obj_palettes: &mut Vec<Vec<u16>>,
    ) {
        if tint.a == 0 || *oam_slot >= 128 {
            return;
        }
        let (dst_w, dst_h) = (x1 - x0, y1 - y0);
        if dst_w <= 0 || dst_h <= 0 || x1 <= 0 || y1 <= 0 || x0 >= 256 || y0 >= 224 {
            return;
        }
        let Some(rect) = sprite.rect(anim_frame) else {
            return;
        };
        let Some(&page_bytes) = sprite.atlas().pages.get(usize::from(rect.page)) else {
            return;
        };
        let Some(page_idx) = self.decode_page(page_bytes) else {
            return;
        };
        let (sx, sy, sw, sh) = match source {
            Some(s) => (
                rect.x.saturating_add(s.x),
                rect.y.saturating_add(s.y),
                s.w.min(rect.w.saturating_sub(s.x)),
                s.h.min(rect.h.saturating_sub(s.y)),
            ),
            None => (rect.x, rect.y, rect.w, rect.h),
        };
        if sw == 0 || sh == 0 {
            return;
        }

        // Fast deduplication for 1:1 16x16 hardware sprites (e.g. multiple enemy/comet instances sharing OBJ VRAM!).
        if dst_w == 16 && dst_h == 16 && sw == 16 && sh == 16 && y0 >= 0 {
            let key: LargeObjKey = (page_idx, sx, sy, flip_x, flip_y, tint, flash);
            if let Some(&(_, base_tile, pal_idx)) =
                large_obj_cache.iter().find(|(k, _, _)| *k == key)
            {
                self.frame.set_oam(
                    *oam_slot, x0 as i16, y0 as u8, base_tile, pal_idx, 2, false, false, true,
                );
                *oam_slot += 1;
                return;
            }
        }

        // Tile across the sprite's screen box using 16x16 or 8x8 hardware OAM blocks.
        let use_large = dst_w > 8 || dst_h > 8;
        let step = if use_large { 16 } else { 8 };
        let unscaled_x = dst_w == i32::from(sw);
        let unscaled_y = dst_h == i32::from(sh);
        let untinted = tint == Rgba::rgb(255, 255, 255) && flash.is_none();
        let page = &self.pages[page_idx].image;

        let mut py = y0;
        while py < y1 && *oam_slot < 128 {
            let mut px = x0;
            while px < x1 && *oam_slot < 128 {
                if px <= -step || px >= 256 || py <= -step || py >= 224 {
                    px += step;
                    continue;
                }
                let mut block = [u16::MAX; 256];
                let mut any_opaque = false;
                let mut unique = [0u16; 15];
                let mut unique_len = 0usize;
                for by in 0..step {
                    let wy = py + by;
                    if wy < y0 || wy >= y1 {
                        continue;
                    }
                    let src_y = if unscaled_y {
                        let off = (wy - y0) as u16;
                        if flip_y { sy + sh - 1 - off } else { sy + off }
                    } else {
                        let v_num = if flip_y {
                            (y1 - 1 - wy) * i32::from(sh)
                        } else {
                            (wy - y0) * i32::from(sh)
                        };
                        sy + ((v_num / dst_h.max(1)) as u16).min(sh - 1)
                    };
                    for bx in 0..step {
                        let wx = px + bx;
                        if wx < x0 || wx >= x1 {
                            continue;
                        }
                        let src_x = if unscaled_x {
                            let off = (wx - x0) as u16;
                            if flip_x { sx + sw - 1 - off } else { sx + off }
                        } else {
                            let u_num = if flip_x {
                                (x1 - 1 - wx) * i32::from(sw)
                            } else {
                                (wx - x0) * i32::from(sw)
                            };
                            sx + ((u_num / dst_w.max(1)) as u16).min(sw - 1)
                        };
                        let [sr, sg, sb, sa] = page.sample(src_x, src_y);
                        if sa < 64 {
                            continue;
                        }
                        let bgr = if untinted {
                            rgb_to_bgr555(sr, sg, sb)
                        } else {
                            let mut r =
                                (((u32::from(sr) * u32::from(tint.r) + 128) * 257) >> 16) as u8;
                            let mut g =
                                (((u32::from(sg) * u32::from(tint.g) + 128) * 257) >> 16) as u8;
                            let mut b =
                                (((u32::from(sb) * u32::from(tint.b) + 128) * 257) >> 16) as u8;
                            if let Some(fl) = flash {
                                let fa = u32::from(fl.a);
                                let inv = 255 - fa;
                                r = (((u32::from(r) * inv + u32::from(fl.r) * fa + 128) * 257)
                                    >> 16) as u8;
                                g = (((u32::from(g) * inv + u32::from(fl.g) * fa + 128) * 257)
                                    >> 16) as u8;
                                b = (((u32::from(b) * inv + u32::from(fl.b) * fa + 128) * 257)
                                    >> 16) as u8;
                            }
                            rgb_to_bgr555(r, g, b)
                        };
                        block[(by as usize) * (step as usize) + (bx as usize)] = bgr;
                        any_opaque = true;
                        if unique_len < 15 && !unique[..unique_len].contains(&bgr) {
                            unique[unique_len] = bgr;
                            unique_len += 1;
                        }
                    }
                }
                if any_opaque && py >= 0 {
                    let pal_idx = assign_obj_palette(obj_palettes, &unique[..unique_len]);
                    let pal_colors = &obj_palettes[usize::from(pal_idx)];
                    if use_large {
                        if let Some(base_tile) = alloc_large_obj_tiles(
                            &mut self.frame,
                            obj_used,
                            max_obj_tile_used,
                            &block,
                            pal_colors,
                        ) {
                            if dst_w == 16 && dst_h == 16 && sw == 16 && sh == 16 {
                                large_obj_cache.push((
                                    (page_idx, sx, sy, flip_x, flip_y, tint, flash),
                                    base_tile,
                                    pal_idx,
                                ));
                            }
                            self.frame.set_oam(
                                *oam_slot, px as i16, py as u8, base_tile, pal_idx, 2, false,
                                false, true,
                            );
                            *oam_slot += 1;
                        }
                    } else {
                        let mut idx8 = [0u8; 64];
                        for y in 0..8 {
                            for x in 0..8 {
                                let c = block[y * 8 + x];
                                if c != u16::MAX {
                                    idx8[y * 8 + x] = nearest_pal_index(pal_colors, c);
                                }
                            }
                        }
                        let encoded = encode_tile_4bpp(&idx8);
                        if let Some(tile_no) = alloc_small_obj_tile(
                            &mut self.frame,
                            obj_used,
                            obj_cache,
                            max_obj_tile_used,
                            &encoded,
                        ) {
                            self.frame.set_oam(
                                *oam_slot, px as i16, py as u8, tile_no, pal_idx, 2, false, false,
                                false,
                            );
                            *oam_slot += 1;
                        }
                    }
                }
                px += step;
            }
            py += step;
        }
    }
}

fn item_layer(item: &DrawItem) -> i8 {
    match item {
        DrawItem::Sprite { layer, .. }
        | DrawItem::SpriteRect { layer, .. }
        | DrawItem::SpriteEx { layer, .. }
        | DrawItem::Text { layer, .. }
        | DrawItem::StyledText { layer, .. }
        | DrawItem::Fill { layer, .. }
        | DrawItem::Target { layer, .. }
        | DrawItem::Video { layer, .. }
        | DrawItem::Polygon { layer, .. }
        | DrawItem::Polyline { layer, .. }
        | DrawItem::Mesh { layer, .. } => *layer,
        _ => 0,
    }
}

fn format_u32(mut v: u32) -> String {
    if v == 0 {
        return String::from("0");
    }
    let mut buf = [0u8; 10];
    let mut i = 10;
    while v > 0 {
        i -= 1;
        buf[i] = b'0' + (v % 10) as u8;
        v /= 10;
    }
    core::str::from_utf8(&buf[i..]).unwrap_or("0").into()
}

fn hud_palette_for(color: Color) -> u8 {
    match color {
        Color::White => 0,
        Color::Yellow => 1,
        Color::Cyan => 2,
        Color::Green => 3,
        Color::Red => 4,
        Color::Orange => 5,
        Color::Gray | Color::Dim | Color::Black => 6,
        Color::Pink | Color::Purple | Color::Blue => 7,
        Color::Clear => 0,
        Color::Rgba(c) => {
            if c.r > 200 && c.g > 180 && c.b < 120 {
                1
            } else if c.b > 180 && c.g > 160 && c.r < 120 {
                2
            } else if c.g > 160 && c.r < 120 {
                3
            } else if c.r > 180 && c.g < 100 {
                4
            } else {
                0
            }
        }
    }
}

fn draw_hud_text(
    frame: &mut PpuFrame,
    text: &str,
    px: i32,
    py: i32,
    color: Color,
    align: Align,
    max_width: Option<i32>,
) {
    let pal = hud_palette_for(color);
    if let Color::Rgba(c) = color {
        // If custom color mapped to palette 7 or 6, also support exact custom color in pal 7 when distinct.
        if pal == 0 && (c.r < 220 || c.g < 220 || c.b < 220) {
            frame.set_cgram(7 * 4 + 1, rgb_to_bgr555(c.r, c.g, c.b));
        }
    }
    let max_chars = max_width
        .map(|w| (w.max(8) / 8) as usize)
        .unwrap_or(32)
        .clamp(1, 32);

    let mut row = py.div_euclid(8);
    for raw_line in text.split('\n') {
        if row >= 28 {
            break;
        }
        let bytes = raw_line.as_bytes();
        let mut offset = 0usize;
        while offset < bytes.len() || (offset == 0 && bytes.is_empty()) {
            let chunk_end = (offset + max_chars).min(bytes.len());
            let slice = &bytes[offset..chunk_end];
            let len = slice.len() as i32;
            let start_col = match align {
                Align::Left => px.div_euclid(8),
                Align::Center => (px - len * 4).div_euclid(8),
                Align::Right => (px - len * 8).div_euclid(8),
            };
            if (0..28).contains(&row) {
                for (i, &ch) in slice.iter().enumerate() {
                    let col = start_col + (i as i32);
                    if (0..32).contains(&col) && ch != b' ' {
                        let glyph = if (0x20..=0x7F).contains(&ch) {
                            u16::from(ch - 0x20)
                        } else {
                            u16::from(b'?' - 0x20)
                        };
                        let entry = pack_map_entry(glyph, pal, true, false, false);
                        frame.set_bg3_entry(col as usize, row as usize, entry);
                    }
                }
            }
            row += 1;
            if bytes.is_empty() {
                break;
            }
            offset = chunk_end;
        }
    }
}

fn ensure_partial_cell(
    cells: &mut [u16; 32 * 28],
    partials: &mut Vec<[u16; 64]>,
    cell_idx: usize,
) -> usize {
    let cur = cells[cell_idx];
    if cur == 0 {
        partials.push([u16::MAX; 64]);
        let idx = partials.len() - 1;
        cells[cell_idx] = (idx + 1) as u16;
        idx
    } else if (cur & 0x8000) != 0 {
        let solid = cur & 0x7FFF;
        partials.push([solid; 64]);
        let idx = partials.len() - 1;
        cells[cell_idx] = (idx + 1) as u16;
        idx
    } else {
        usize::from(cur - 1)
    }
}

fn fill_bg1_rect(
    cells: &mut [u16; 32 * 28],
    partials: &mut Vec<[u16; 64]>,
    [x0, y0, x1, y1]: [i32; 4],
    bgr: u16,
) {
    let cx0 = x0.clamp(0, i32::from(SCREEN_WIDTH)) as usize;
    let cy0 = y0.clamp(0, i32::from(SCREEN_HEIGHT)) as usize;
    let cx1 = x1.clamp(0, i32::from(SCREEN_WIDTH)) as usize;
    let cy1 = y1.clamp(0, i32::from(SCREEN_HEIGHT)) as usize;
    if cx0 >= cx1 || cy0 >= cy1 {
        return;
    }
    let solid_tag = 0x8000 | (bgr & 0x7FFF);
    for ty in (cy0 / 8)..=((cy1 - 1) / 8) {
        let ty0 = ty * 8;
        let full_y = cy0 <= ty0 && cy1 >= ty0 + 8;
        for tx in (cx0 / 8)..=((cx1 - 1) / 8) {
            let tx0 = tx * 8;
            if full_y && cx0 <= tx0 && cx1 >= tx0 + 8 {
                cells[ty * 32 + tx] = solid_tag;
            } else {
                let p_idx = ensure_partial_cell(cells, partials, ty * 32 + tx);
                let tile = &mut partials[p_idx];
                let py0 = cy0.max(ty0) - ty0;
                let py1 = cy1.min(ty0 + 8) - ty0;
                let px0 = cx0.max(tx0) - tx0;
                let px1 = cx1.min(tx0 + 8) - tx0;
                for py in py0..py1 {
                    tile[py * 8 + px0..py * 8 + px1].fill(bgr);
                }
            }
        }
    }
}

fn fill_bg1_ellipse(
    cells: &mut [u16; 32 * 28],
    partials: &mut Vec<[u16; 64]>,
    [x0, y0, x1, y1]: [i32; 4],
    bgr: u16,
) {
    let w = (x1 - x0).max(1);
    let h = (y1 - y0).max(1);
    let cx2 = x0 + x1;
    let cy2 = y0 + y1;
    let rx2 = i64::from(w) * i64::from(w);
    let ry2 = i64::from(h) * i64::from(h);
    let limit = rx2 * ry2;
    let px0 = x0.clamp(0, i32::from(SCREEN_WIDTH));
    let py0 = y0.clamp(0, i32::from(SCREEN_HEIGHT));
    let px1 = x1.clamp(0, i32::from(SCREEN_WIDTH));
    let py1 = y1.clamp(0, i32::from(SCREEN_HEIGHT));
    for y in py0..py1 {
        let dy2 = i64::from(2 * y + 1 - cy2);
        for x in px0..px1 {
            let dx2 = i64::from(2 * x + 1 - cx2);
            if dx2 * dx2 * ry2 + dy2 * dy2 * rx2 <= limit {
                let ux = x as usize;
                let uy = y as usize;
                let p_idx = ensure_partial_cell(cells, partials, (uy / 8) * 32 + (ux / 8));
                partials[p_idx][(uy & 7) * 8 + (ux & 7)] = bgr;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_shape_oam(
    frame: &mut PpuFrame,
    oam_slot: &mut usize,
    obj_used: &mut [bool; OBJ_CHR_TILES],
    obj_cache: &mut Vec<([u8; 32], u16)>,
    max_obj_tile_used: &mut usize,
    obj_palettes: &mut Vec<Vec<u16>>,
    [x0, y0, x1, y1]: [i32; 4],
    shape: FillShape,
    bgr: u16,
) {
    if *oam_slot >= 128 {
        return;
    }
    let w = x1 - x0;
    let h = y1 - y0;
    if w <= 0 || h <= 0 || x1 <= 0 || y1 <= 0 || x0 >= 256 || !(0..224).contains(&y0) {
        return;
    }
    let large = w > 8 || h > 8;
    let step = if large { 16 } else { 8 };
    let pal_idx = assign_obj_palette(obj_palettes, &[bgr]);
    let pal_colors = &obj_palettes[usize::from(pal_idx)];
    let color_slot = nearest_pal_index(pal_colors, bgr);

    let cx2 = w;
    let cy2 = h;
    let rx2 = i64::from(w.max(1)) * i64::from(w.max(1));
    let ry2 = i64::from(h.max(1)) * i64::from(h.max(1));
    let limit = rx2 * ry2;

    if large {
        let mut block = [u16::MAX; 256];
        for by in 0..h.min(16) {
            let dy2 = i64::from(2 * by + 1 - cy2);
            for bx in 0..w.min(16) {
                let inside = match shape {
                    FillShape::Rect => true,
                    FillShape::Ellipse => {
                        let dx2 = i64::from(2 * bx + 1 - cx2);
                        dx2 * dx2 * ry2 + dy2 * dy2 * rx2 <= limit
                    }
                };
                if inside {
                    block[(by as usize) * 16 + (bx as usize)] = bgr;
                }
            }
        }
        if let Some(base_tile) =
            alloc_large_obj_tiles(frame, obj_used, max_obj_tile_used, &block, pal_colors)
        {
            frame.set_oam(
                *oam_slot, x0 as i16, y0 as u8, base_tile, pal_idx, 2, false, false, true,
            );
            *oam_slot += 1;
        }
    } else {
        let mut idx8 = [0u8; 64];
        for by in 0..h.min(step) {
            let dy2 = i64::from(2 * by + 1 - cy2);
            for bx in 0..w.min(step) {
                let inside = match shape {
                    FillShape::Rect => true,
                    FillShape::Ellipse => {
                        let dx2 = i64::from(2 * bx + 1 - cx2);
                        dx2 * dx2 * ry2 + dy2 * dy2 * rx2 <= limit
                    }
                };
                if inside {
                    idx8[(by as usize) * 8 + (bx as usize)] = color_slot;
                }
            }
        }
        let encoded = encode_tile_4bpp(&idx8);
        if let Some(tile_no) =
            alloc_small_obj_tile(frame, obj_used, obj_cache, max_obj_tile_used, &encoded)
        {
            frame.set_oam(
                *oam_slot, x0 as i16, y0 as u8, tile_no, pal_idx, 2, false, false, false,
            );
            *oam_slot += 1;
        }
    }
}

fn assign_obj_palette(palettes: &mut Vec<Vec<u16>>, needed: &[u16]) -> u8 {
    for (idx, pal) in palettes.iter_mut().enumerate() {
        let missing = needed.iter().filter(|c| !pal.contains(c)).count();
        if pal.len() + missing <= 15 {
            for &c in needed {
                if !pal.contains(&c) {
                    pal.push(c);
                }
            }
            return idx as u8;
        }
    }
    if palettes.len() < 8 {
        let mut fresh = Vec::new();
        for &c in needed.iter().take(15) {
            if !fresh.contains(&c) {
                fresh.push(c);
            }
        }
        palettes.push(fresh);
        return (palettes.len() - 1) as u8;
    }
    0
}

fn nearest_pal_index(pal: &[u16], target: u16) -> u8 {
    if let Some(pos) = pal.iter().position(|&c| c == target) {
        return (pos + 1) as u8;
    }
    let [tr, tg, tb] = bgr555_to_rgb(target).map(i32::from);
    let mut best = 1u8;
    let mut best_dist = i32::MAX;
    for (i, &c) in pal.iter().enumerate() {
        let [r, g, b] = bgr555_to_rgb(c).map(i32::from);
        let d = (tr - r) * (tr - r) + (tg - g) * (tg - g) + (tb - b) * (tb - b);
        if d < best_dist {
            best_dist = d;
            best = (i + 1) as u8;
        }
    }
    best
}

fn alloc_small_obj_tile(
    frame: &mut PpuFrame,
    used: &mut [bool; OBJ_CHR_TILES],
    cache: &mut Vec<([u8; 32], u16)>,
    max_used: &mut usize,
    encoded: &[u8; 32],
) -> Option<u16> {
    if let Some(&(_, tile)) = cache.iter().find(|(bytes, _)| bytes == encoded) {
        return Some(tile);
    }
    let slot = used.iter().position(|&u| !u)?;
    used[slot] = true;
    *max_used = (*max_used).max(slot + 1);
    frame.set_obj_tile(slot, encoded);
    cache.push((*encoded, slot as u16));
    Some(slot as u16)
}

fn alloc_large_obj_tiles(
    frame: &mut PpuFrame,
    used: &mut [bool; OBJ_CHR_TILES],
    max_used: &mut usize,
    block: &[u16; 256],
    pal_colors: &[u16],
) -> Option<u16> {
    // SNES 16x16 sprite at base `T` uses `T, T+1, T+16, T+17` in 16-column OBJ character memory.
    let mut found = None;
    for row in (0..8).step_by(2) {
        for col in (0..16).step_by(2) {
            let t = row * 16 + col;
            if t + 17 < OBJ_CHR_TILES && !used[t] && !used[t + 1] && !used[t + 16] && !used[t + 17]
            {
                found = Some(t);
                break;
            }
        }
        if found.is_some() {
            break;
        }
    }
    let base = found?;
    for (quad, (qx, qy, slot)) in [
        (0usize, 0usize, base),
        (8, 0, base + 1),
        (0, 8, base + 16),
        (8, 8, base + 17),
    ]
    .into_iter()
    .enumerate()
    {
        let _ = quad;
        let mut idx8 = [0u8; 64];
        for y in 0..8 {
            for x in 0..8 {
                let c = block[(qy + y) * 16 + (qx + x)];
                if c != u16::MAX {
                    idx8[y * 8 + x] = nearest_pal_index(pal_colors, c);
                }
            }
        }
        used[slot] = true;
        *max_used = (*max_used).max(slot + 1);
        frame.set_obj_tile(slot, &encode_tile_4bpp(&idx8));
    }
    Some(base as u16)
}

fn solid_tile_4bpp(slot: u8) -> [u8; 32] {
    let b0 = if (slot & 1) != 0 { 0xFF } else { 0x00 };
    let b1 = if (slot & 2) != 0 { 0xFF } else { 0x00 };
    let b2 = if (slot & 4) != 0 { 0xFF } else { 0x00 };
    let b3 = if (slot & 8) != 0 { 0xFF } else { 0x00 };
    let mut out = [0u8; 32];
    let mut row = 0;
    while row < 8 {
        out[row * 2] = b0;
        out[row * 2 + 1] = b1;
        out[16 + row * 2] = b2;
        out[16 + row * 2 + 1] = b3;
        row += 1;
    }
    out
}

fn encode_bg1_layer(frame: &mut PpuFrame, cells: &[u16; 32 * 28], partials: &[[u16; 64]]) -> usize {
    frame.set_bg1_tile(0, &[0u8; 32]);
    let mut next_tile: usize = 1;
    let mut tile_cache: Vec<([u8; 32], u16)> = Vec::new();
    let mut solid_cache = [0u16; 6 * 16];
    let mut bg_palettes: Vec<Vec<u16>> = Vec::new();

    for ty in 0..28usize {
        for tx in 0..32usize {
            let cell = cells[ty * 32 + tx];
            if cell == 0 {
                continue;
            }
            if (cell & 0x8000) != 0 {
                let bgr = cell & 0x7FFF;
                let pal_offset = assign_bg1_palette(&mut bg_palettes, &[bgr]);
                let slot = nearest_pal_index(&bg_palettes[usize::from(pal_offset)], bgr);
                let snes_pal = 2 + pal_offset;
                let cache_key = usize::from(pal_offset) * 16 + usize::from(slot & 0x0F);
                let mut tile_no = solid_cache[cache_key];
                if tile_no == 0 {
                    let encoded = solid_tile_4bpp(slot);
                    tile_no = if let Some(&(_, t)) = tile_cache.iter().find(|(b, _)| *b == encoded)
                    {
                        t
                    } else if next_tile < BG1_CHR_TILES {
                        let t = next_tile as u16;
                        frame.set_bg1_tile(next_tile, &encoded);
                        tile_cache.push((encoded, t));
                        next_tile += 1;
                        t
                    } else {
                        1
                    };
                    solid_cache[cache_key] = tile_no;
                }
                frame.set_bg1_entry(
                    tx,
                    ty,
                    pack_map_entry(tile_no, snes_pal, false, false, false),
                );
                continue;
            }

            let tile_pixels = &partials[usize::from(cell - 1)];
            let mut unique = [0u16; 15];
            let mut unique_len = 0usize;
            let mut any_opaque = false;
            for &c in tile_pixels {
                if c != u16::MAX {
                    any_opaque = true;
                    if unique_len < 15 && !unique[..unique_len].contains(&c) {
                        unique[unique_len] = c;
                        unique_len += 1;
                    }
                }
            }
            if !any_opaque {
                frame.set_bg1_entry(tx, ty, 0);
                continue;
            }
            let pal_offset = assign_bg1_palette(&mut bg_palettes, &unique[..unique_len]);
            let pal_colors = &bg_palettes[usize::from(pal_offset)];
            let snes_pal = 2 + pal_offset;

            let mut idx8 = [0u8; 64];
            for (i, &c) in tile_pixels.iter().enumerate() {
                if c != u16::MAX {
                    idx8[i] = nearest_pal_index(pal_colors, c);
                }
            }
            let encoded = encode_tile_4bpp(&idx8);
            let tile_no = if let Some(&(_, t)) = tile_cache.iter().find(|(b, _)| *b == encoded) {
                t
            } else if next_tile < BG1_CHR_TILES {
                let t = next_tile as u16;
                frame.set_bg1_tile(next_tile, &encoded);
                tile_cache.push((encoded, t));
                next_tile += 1;
                t
            } else {
                1
            };
            frame.set_bg1_entry(
                tx,
                ty,
                pack_map_entry(tile_no, snes_pal, false, false, false),
            );
        }
    }

    for (p_idx, colors) in bg_palettes.iter().enumerate().take(6) {
        let snes_pal = 2 + p_idx;
        for (c_idx, &bgr) in colors.iter().enumerate().take(15) {
            frame.set_cgram(snes_pal * 16 + 1 + c_idx, bgr);
        }
    }
    next_tile
}

fn assign_bg1_palette(palettes: &mut Vec<Vec<u16>>, needed: &[u16]) -> u8 {
    for (idx, pal) in palettes.iter_mut().enumerate() {
        let missing = needed.iter().filter(|c| !pal.contains(c)).count();
        if pal.len() + missing <= 15 {
            for &c in needed {
                if !pal.contains(&c) {
                    pal.push(c);
                }
            }
            return idx as u8;
        }
    }
    if palettes.len() < 6 {
        let mut fresh = Vec::new();
        for &c in needed.iter().take(15) {
            if !fresh.contains(&c) {
                fresh.push(c);
            }
        }
        palettes.push(fresh);
        return (palettes.len() - 1) as u8;
    }
    0
}
