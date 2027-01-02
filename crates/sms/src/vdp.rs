//! Sega Master System Mode-4 VDP (`256 x 192`) hardware structures and software Mode-4 RGBA renderer.

use alloc::vec;
use alloc::vec::Vec;

pub const SCREEN_WIDTH: usize = 256;
pub const SCREEN_HEIGHT: usize = 192;
pub const CRAM_BYTES: usize = 32;
pub const TILE_BYTES: usize = 32;
pub const MAX_TILES: usize = 256;
pub const NAME_TABLE_COLS: usize = 32;
pub const NAME_TABLE_VISIBLE_ROWS: usize = 24;
pub const NAME_TABLE_ROWS: usize = 28;
pub const NAME_TABLE_WORDS: usize = NAME_TABLE_COLS * NAME_TABLE_ROWS;
pub const MAX_SPRITES: usize = 64;
pub const SAT_TERMINATOR: u8 = 0xD0;

/// Name Table attribute bit flags (VRAM `0x3800..0x3EFF`, 16-bit little-endian words).
pub mod nt_flags {
    /// Bit 9: Horizontal flip.
    pub const H_FLIP: u16 = 1 << 9;
    /// Bit 10: Vertical flip.
    pub const V_FLIP: u16 = 1 << 10;
    /// Bit 11: Use Sprite Palette (`cram[16..32]`) instead of BG Palette (`cram[0..16]`).
    pub const SPRITE_PALETTE: u16 = 1 << 11;
    /// Bit 12: Tile appears in front of sprites (except transparent pixel index 0).
    pub const PRIORITY: u16 = 1 << 12;
}

/// Quantizes 8-bit sRGB `(r, g, b)` to a 6-bit Sega Master System CRAM byte (`--BBGGRR`).
pub const fn rgb_to_cram(r: u8, g: u8, b: u8) -> u8 {
    (r >> 6) | ((g >> 6) << 2) | ((b >> 6) << 4)
}

/// Expands a 6-bit Sega Master System CRAM byte (`--BBGGRR`) to 8-bit sRGB `[r, g, b]`.
pub const fn cram_to_rgb(cram_byte: u8) -> [u8; 3] {
    let r2 = cram_byte & 0x03;
    let g2 = (cram_byte >> 2) & 0x03;
    let b2 = (cram_byte >> 4) & 0x03;
    [r2 * 85, g2 * 85, b2 * 85]
}

/// Encodes an `8 x 8` grid of 4-bit palette indices (`0..16`) into a 32-byte Mode-4 interleaved 4bpp planar tile.
/// Each row `y` occupies 4 consecutive bytes `[bp0, bp1, bp2, bp3]`, MSB bit 7 = leftmost pixel `x = 0`.
pub fn encode_tile(pixels: &[[u8; 8]; 8]) -> [u8; TILE_BYTES] {
    let mut out = [0u8; TILE_BYTES];
    for (y, row) in pixels.iter().enumerate() {
        let (mut bp0, mut bp1, mut bp2, mut bp3) = (0u8, 0u8, 0u8, 0u8);
        for (x, &idx) in row.iter().enumerate() {
            let bit = 1u8 << (7 - x);
            if idx & 0x01 != 0 {
                bp0 |= bit;
            }
            if idx & 0x02 != 0 {
                bp1 |= bit;
            }
            if idx & 0x04 != 0 {
                bp2 |= bit;
            }
            if idx & 0x08 != 0 {
                bp3 |= bit;
            }
        }
        let base = y * 4;
        out[base] = bp0;
        out[base + 1] = bp1;
        out[base + 2] = bp2;
        out[base + 3] = bp3;
    }
    out
}

/// Decodes the 4-bit palette index (`0..16`) at `(x, y)` (`0..8`, `0..8`) from a 32-byte Mode-4 planar tile.
pub const fn decode_tile_pixel(tile: &[u8; TILE_BYTES], x: usize, y: usize) -> u8 {
    let base = (y & 7) * 4;
    let shift = 7 - (x & 7);
    ((tile[base] >> shift) & 1)
        | (((tile[base + 1] >> shift) & 1) << 1)
        | (((tile[base + 2] >> shift) & 1) << 2)
        | (((tile[base + 3] >> shift) & 1) << 3)
}

/// Shifts `y == 0xD0` (`208`) by 1 pixel (`0xD1`) so a live sprite at Y=208 never terminates the Mode-4 SAT early.
pub const fn sanitize_sat_y(y: u8) -> u8 {
    if y == SAT_TERMINATOR {
        SAT_TERMINATOR + 1
    } else {
        y
    }
}

/// One complete Sega Master System Mode-4 VDP + SN76489 PSG hardware frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VdpFrame {
    /// 32-byte 6-bit `--BBGGRR` CRAM (`0..16` BG palette, `16..32` Sprite palette).
    pub cram: [u8; CRAM_BYTES],
    /// Up to 256 4bpp planar 8x8 tiles (VRAM `0x0000..0x1FFF`). Tile 0 is always blank transparent `[0; 32]`.
    pub tiles: Vec<[u8; TILE_BYTES]>,
    /// `32 x 28` Name Table words (VRAM `0x3800..0x3EFF`).
    pub name_table: [u16; NAME_TABLE_WORDS],
    /// Horizontal BG scroll (`VDP R8`).
    pub scroll_x: u8,
    /// Vertical BG scroll (`VDP R9`, wraps modulo 224 = `28 * 8`).
    pub scroll_y: u8,
    /// 64-entry SAT Y table (VRAM `0x3F00..0x3F3F`), terminated by `0xD0` when `< 64` sprites are active.
    pub sat_y: [u8; MAX_SPRITES],
    /// 64-entry SAT `(X, tile)` table (VRAM `0x3F80..0x3FFF`).
    pub sat_xn: [u8; MAX_SPRITES * 2],
    /// Number of active hardware sprites (`0..=64`).
    pub sprite_count: u8,
    /// SN76489 port `0x7F` command bytes emitted on this frame (up to 32 bytes).
    pub psg_cmds: Vec<u8>,
}

impl Default for VdpFrame {
    fn default() -> VdpFrame {
        Self::new()
    }
}

impl VdpFrame {
    /// Creates an empty Mode-4 frame with Tile 0 reserved as blank and SAT terminated at slot 0 (`0xD0`).
    pub fn new() -> VdpFrame {
        let mut sat_y = [0u8; MAX_SPRITES];
        sat_y[0] = SAT_TERMINATOR;
        VdpFrame {
            cram: [0u8; CRAM_BYTES],
            tiles: vec![[0u8; TILE_BYTES]],
            name_table: [0u16; NAME_TABLE_WORDS],
            scroll_x: 0,
            scroll_y: 0,
            sat_y,
            sat_xn: [0u8; MAX_SPRITES * 2],
            sprite_count: 0,
            psg_cmds: Vec::new(),
        }
    }

    /// Resets the frame to empty while retaining allocated tile capacity.
    pub fn clear(&mut self, backdrop_cram: u8) {
        self.cram = [0u8; CRAM_BYTES];
        self.cram[0] = backdrop_cram & 0x3F;
        self.cram[16] = backdrop_cram & 0x3F;
        self.tiles.clear();
        self.tiles.push([0u8; TILE_BYTES]);
        self.name_table.fill(0);
        self.scroll_x = 0;
        self.scroll_y = 0;
        self.sat_y.fill(0);
        self.sat_y[0] = SAT_TERMINATOR;
        self.sat_xn.fill(0);
        self.sprite_count = 0;
        self.psg_cmds.clear();
    }

    /// Interns `tile` (deduplicating against existing tiles) and returns its 8-bit tile index, if capacity remains.
    pub fn intern_tile(&mut self, tile: [u8; TILE_BYTES]) -> Option<u8> {
        if let Some(pos) = self.tiles.iter().position(|t| *t == tile) {
            return u8::try_from(pos).ok();
        }
        if self.tiles.len() >= MAX_TILES {
            return None;
        }
        let idx = self.tiles.len() as u8;
        self.tiles.push(tile);
        Some(idx)
    }

    /// Interns an 8x8 solid tile filled with 4-bit palette index `palette_idx`.
    pub fn push_solid_tile(&mut self, palette_idx: u8) -> u8 {
        let cell = [[palette_idx & 0x0F; 8]; 8];
        self.intern_tile(encode_tile(&cell)).unwrap_or(0)
    }

    /// Appends one hardware sprite to the SAT, automatically guarding `y == 0xD0` (`208`).
    pub fn push_sprite(&mut self, x: u8, y: u8, tile_idx: u8) -> bool {
        let slot = usize::from(self.sprite_count);
        if slot >= MAX_SPRITES {
            return false;
        }
        self.sat_y[slot] = sanitize_sat_y(y);
        self.sat_xn[slot * 2] = x;
        self.sat_xn[slot * 2 + 1] = tile_idx;
        self.sprite_count += 1;
        if usize::from(self.sprite_count) < MAX_SPRITES {
            self.sat_y[usize::from(self.sprite_count)] = SAT_TERMINATOR;
        }
        true
    }

    /// Places the `0xD0` SAT terminator immediately after the active sprites when `sprite_count < 64`.
    pub fn finalize_sat(&mut self) {
        let n = usize::from(self.sprite_count);
        if n < MAX_SPRITES {
            self.sat_y[n] = SAT_TERMINATOR;
        }
    }
}

/// Software Mode-4 VDP renderer: renders a `256 x 192` RGBA8 image (`256 * 192 * 4 = 196,608` bytes) from `frame`.
pub fn render_rgba(frame: &VdpFrame) -> Vec<u8> {
    let mut out = vec![0u8; SCREEN_WIDTH * SCREEN_HEIGHT * 4];
    let mut bg_priority = [false; SCREEN_WIDTH * SCREEN_HEIGHT];
    let backdrop = cram_to_rgb(frame.cram[16]);

    // 1. Render 32x24 visible Name Table background (with R8 horizontal & R9 vertical scroll).
    for py in 0..SCREEN_HEIGHT {
        let scrolled_y = (py + usize::from(frame.scroll_y)) % (NAME_TABLE_ROWS * 8);
        let tile_row = scrolled_y / 8;
        let fine_y = scrolled_y & 7;
        for px in 0..SCREEN_WIDTH {
            // SMS VDP R8 horizontal scroll moves BG right by scroll_x: source X = (px - scroll_x) & 0xFF.
            let scrolled_x = px.wrapping_sub(usize::from(frame.scroll_x)) & 0xFF;
            let tile_col = scrolled_x / 8;
            let fine_x = scrolled_x & 7;
            let word = frame.name_table[tile_row * NAME_TABLE_COLS + tile_col];
            let tile_idx = usize::from(word & 0x01FF);
            let fx = if word & nt_flags::H_FLIP != 0 {
                7 - fine_x
            } else {
                fine_x
            };
            let fy = if word & nt_flags::V_FLIP != 0 {
                7 - fine_y
            } else {
                fine_y
            };
            let color_idx = frame
                .tiles
                .get(tile_idx)
                .map_or(0, |tile| decode_tile_pixel(tile, fx, fy));
            let pal_base = if word & nt_flags::SPRITE_PALETTE != 0 {
                16
            } else {
                0
            };
            let rgb = if color_idx == 0 {
                cram_to_rgb(frame.cram[0])
            } else {
                if word & nt_flags::PRIORITY != 0 {
                    bg_priority[py * SCREEN_WIDTH + px] = true;
                }
                cram_to_rgb(frame.cram[pal_base + usize::from(color_idx)])
            };
            let dst = (py * SCREEN_WIDTH + px) * 4;
            out[dst] = rgb[0];
            out[dst + 1] = rgb[1];
            out[dst + 2] = rgb[2];
            out[dst + 3] = 255;
        }
    }
    let _ = backdrop;

    // 2. Render up to 64 SAT hardware sprites until 0xD0 terminator (lowest index wins priority on SMS VDP!).
    let mut sprite_claimed = [false; SCREEN_WIDTH * SCREEN_HEIGHT];
    for i in 0..MAX_SPRITES {
        let sy = frame.sat_y[i];
        if sy == SAT_TERMINATOR {
            break;
        }
        let sx = usize::from(frame.sat_xn[i * 2]);
        let tile_idx = usize::from(frame.sat_xn[i * 2 + 1]);
        let Some(tile) = frame.tiles.get(tile_idx) else {
            continue;
        };
        let top = usize::from(sy);
        if top >= SCREEN_HEIGHT {
            continue;
        }
        for ty in 0..8 {
            let py = top + ty;
            if py >= SCREEN_HEIGHT {
                break;
            }
            for tx in 0..8 {
                let px = sx + tx;
                if px >= SCREEN_WIDTH {
                    break;
                }
                let cell = py * SCREEN_WIDTH + px;
                if sprite_claimed[cell] {
                    continue;
                }
                let color_idx = decode_tile_pixel(tile, tx, ty);
                if color_idx == 0 {
                    continue;
                }
                sprite_claimed[cell] = true;
                if bg_priority[cell] {
                    continue;
                }
                let rgb = cram_to_rgb(frame.cram[16 + usize::from(color_idx)]);
                let dst = cell * 4;
                out[dst] = rgb[0];
                out[dst + 1] = rgb[1];
                out[dst + 2] = rgb[2];
                out[dst + 3] = 255;
            }
        }
    }
    out
}
