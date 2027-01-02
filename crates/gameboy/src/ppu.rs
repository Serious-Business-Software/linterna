//! DMG 160x144 4-shade PPU hardware representation, `DrawList` tile/OAM projection,
//! fixed-size ABI serialization for Wasm/SM83 VBlank DMA, and software RGBA rendering.

use crate::apu::ApuState;
use crate::font::{circle_sprite_tile, glyph_tile, solid_tile};
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use fixed::{Fx, Vec2Fx, WorldPos};
use game::one_bit::BitPage;
use game::text::Align;
use game::{Color, DrawItem, DrawList, FillShape, Rgba, SCREEN_SIZE, Space, SpriteId, View};

pub const SCREEN_WIDTH: u16 = 160;
pub const SCREEN_HEIGHT: u16 = 144;
pub const BG_MAP_COLS: usize = 32;
pub const BG_MAP_ROWS: usize = 32;
pub const BG_MAP_LEN: usize = BG_MAP_COLS * BG_MAP_ROWS;
pub const MAX_OAM_SPRITES: usize = 40;
pub const MAX_VRAM_TILES: usize = 256;
pub const TILE_BYTES: usize = 16;

/// Fixed-size binary frame buffer layout shared between the Wasm game shim and the SM83 VBlank DMA kernel:
/// - `0..4`: magic `"GBF1"`
/// - `4..12`: `lcdc`, `bgp`, `obp0`, `obp1`, `scx`, `scy`, `wx`, `wy`
/// - `12..14`: `tile_count` (`u16` little-endian)
/// - `14..16`: `bg_generation` / `tiles_generation` (`u8`, `u8`)
/// - `16..36`: `ApuState` (20 bytes)
/// - `36..1060`: `bg_map` (`1024` bytes)
/// - `1060..1220`: `oam` (`40 * 4 = 160` bytes)
/// - `1220..5316`: `tiles` (`256 * 16 = 4096` bytes)
pub const ABI_MAGIC: [u8; 4] = *b"GBF1";
pub const ABI_OFFSET_APU: usize = 16;
pub const ABI_OFFSET_BG_MAP: usize = 36;
pub const ABI_OFFSET_OAM: usize = ABI_OFFSET_BG_MAP + BG_MAP_LEN;
pub const ABI_OFFSET_TILES: usize = ABI_OFFSET_OAM + MAX_OAM_SPRITES * 4;
pub const ABI_BYTES: usize = ABI_OFFSET_TILES + MAX_VRAM_TILES * TILE_BYTES;

const TILE_BG_SHADE_0: u8 = 0;
const TILE_OAM_SOLID_1: u8 = 4;
const TILE_OAM_SOLID_2: u8 = 5;
const TILE_OAM_SOLID_3: u8 = 6;
const TILE_OAM_CIRCLE_1: u8 = 7;
const TILE_OAM_CIRCLE_2: u8 = 8;
const TILE_OAM_CIRCLE_3: u8 = 9;
const TILE_ASCII_BASE: u8 = 32;
const TILE_DYNAMIC_BASE: usize = 128;

pub const OAM_FLAG_PALETTE1: u8 = 1 << 4;
pub const OAM_FLAG_FLIP_X: u8 = 1 << 5;
pub const OAM_FLAG_FLIP_Y: u8 = 1 << 6;
pub const OAM_FLAG_BG_PRIORITY: u8 = 1 << 7;

/// Classic DMG olive-green LCD palette (`Lightest` .. `Darkest`).
pub const DMG_GREEN_RGBA: [[u8; 4]; 4] = [
    [155, 188, 15, 255],
    [139, 172, 15, 255],
    [48, 98, 48, 255],
    [15, 56, 15, 255],
];

/// Game Boy Pocket neutral greyscale LCD palette (`Lightest` .. `Darkest`).
pub const DMG_GRAY_RGBA: [[u8; 4]; 4] = [
    [232, 232, 224, 255],
    [168, 168, 160, 255],
    [96, 96, 88, 255],
    [24, 24, 20, 255],
];

/// Host preview color scheme for software DMG PPU rendering.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PaletteKind {
    #[default]
    DmgGreen,
    PocketGray,
}

impl PaletteKind {
    pub const fn rgba(self, shade: Shade) -> [u8; 4] {
        match self {
            PaletteKind::DmgGreen => DMG_GREEN_RGBA[shade as usize],
            PaletteKind::PocketGray => DMG_GRAY_RGBA[shade as usize],
        }
    }
}

/// The four physical DMG LCD shades (`0` = lightest/off, `3` = darkest/on).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Shade {
    #[default]
    Lightest = 0,
    Light = 1,
    Dark = 2,
    Darkest = 3,
}

impl Shade {
    pub const fn from_bits(bits: u8) -> Shade {
        match bits & 0b11 {
            0 => Shade::Lightest,
            1 => Shade::Light,
            2 => Shade::Dark,
            _ => Shade::Darkest,
        }
    }

    /// Quantizes straight-alpha sRGB into one of the four DMG shades (`None` when transparent).
    pub const fn from_rgba(c: Rgba) -> Option<Shade> {
        if c.a < 96 {
            return None;
        }
        let luma = ((77 * (c.r as u32) + 150 * (c.g as u32) + 29 * (c.b as u32)) >> 8) as u8;
        Some(if luma >= 192 {
            Shade::Lightest
        } else if luma >= 120 {
            Shade::Light
        } else if luma >= 56 {
            Shade::Dark
        } else {
            Shade::Darkest
        })
    }

    /// Quantizes a Linterna [`Color`] into one of the four DMG shades (`None` for `Color::Clear`).
    pub const fn from_color(color: Color) -> Option<Shade> {
        Self::from_rgba(color.rgba())
    }

    pub const fn contrast_ink(self) -> Shade {
        match self {
            Shade::Lightest | Shade::Light => Shade::Darkest,
            Shade::Dark | Shade::Darkest => Shade::Lightest,
        }
    }
}

/// One 8x8 2bpp Game Boy VRAM tile (16 bytes: 2 bitplane bytes per row, LSB plane first).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tile2bpp(pub [u8; TILE_BYTES]);

impl Default for Tile2bpp {
    fn default() -> Self {
        Tile2bpp([0u8; TILE_BYTES])
    }
}

impl Tile2bpp {
    pub fn from_pixels(pixels: &[[u8; 8]; 8]) -> Tile2bpp {
        let mut bytes = [0u8; TILE_BYTES];
        for (y, row) in pixels.iter().enumerate() {
            let mut lo = 0u8;
            let mut hi = 0u8;
            for (x, &val) in row.iter().enumerate() {
                let bit = 7 - x;
                lo |= (val & 1) << bit;
                hi |= ((val >> 1) & 1) << bit;
            }
            bytes[y * 2] = lo;
            bytes[y * 2 + 1] = hi;
        }
        Tile2bpp(bytes)
    }

    pub const fn pixel(&self, x: usize, y: usize) -> u8 {
        if x >= 8 || y >= 8 {
            return 0;
        }
        let bit = 7 - x;
        let lo = (self.0[y * 2] >> bit) & 1;
        let hi = (self.0[y * 2 + 1] >> bit) & 1;
        lo | (hi << 1)
    }

    pub const fn as_bytes(&self) -> &[u8; TILE_BYTES] {
        &self.0
    }
}

/// One 4-byte hardware OAM entry (`0xFE00..0xFE9F`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OamSprite {
    /// Screen Y + 16 (`0` or `>= 160` hides the sprite).
    pub y: u8,
    /// Screen X + 8 (`0` or `>= 168` hides the sprite).
    pub x: u8,
    /// Tile index in `$8000..$8FFF`.
    pub tile: u8,
    /// Attribute flags (`OAM_FLAG_*`).
    pub flags: u8,
}

impl OamSprite {
    pub const fn is_visible(self) -> bool {
        self.y > 0 && self.y < 160 && self.x > 0 && self.x < 168
    }
}

/// Complete DMG hardware video + audio frame state ready for VBlank DMA or software preview.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PpuState {
    pub lcdc: u8,
    pub bgp: u8,
    pub obp0: u8,
    pub obp1: u8,
    pub scx: u8,
    pub scy: u8,
    pub wx: u8,
    pub wy: u8,
    pub bg_generation: u8,
    pub tiles_generation: u8,
    pub bg_map: [u8; BG_MAP_LEN],
    pub oam: [OamSprite; MAX_OAM_SPRITES],
    pub apu: ApuState,
    tiles: Vec<Tile2bpp>,
    font_bg: Option<Shade>,
    /// Which of the slots for a game's own tiles this frame uses.
    used: [bool; MAX_VRAM_TILES - TILE_DYNAMIC_BASE],
    /// Whether a tile of this frame found no slot.
    missed: bool,
}

impl Default for PpuState {
    fn default() -> Self {
        Self::new()
    }
}

impl PpuState {
    pub fn new() -> PpuState {
        let mut state = PpuState {
            // LCD on (7), Window $9C00 (6), BG $8000 unsigned (4), OBJ 8x8 on (1), BG on (0)
            lcdc: 0x93,
            // BGP: idx 0 -> 0 (Lightest), 1 -> 1 (Light), 2 -> 2 (Dark), 3 -> 3 (Darkest)
            bgp: 0xE4,
            // OBP0: idx 0 transparent, idx 1 -> 0 (Lightest), idx 2 -> 2 (Dark), idx 3 -> 3 (Darkest)
            obp0: 0xE0,
            // OBP1: idx 0 transparent, idx 1 -> 1 (Light), idx 2 -> 1 (Light), idx 3 -> 3 (Darkest)
            obp1: 0xD4,
            scx: 0,
            scy: 0,
            wx: 7,
            wy: 144,
            bg_generation: 1,
            tiles_generation: 1,
            bg_map: [TILE_BG_SHADE_0; BG_MAP_LEN],
            oam: [OamSprite::default(); MAX_OAM_SPRITES],
            apu: ApuState::default(),
            tiles: Vec::with_capacity(MAX_VRAM_TILES),
            font_bg: None,
            used: [false; MAX_VRAM_TILES - TILE_DYNAMIC_BASE],
            missed: false,
        };
        state.ensure_base_tiles(Shade::Lightest);
        state
    }

    pub fn tiles(&self) -> &[Tile2bpp] {
        &self.tiles
    }

    /// Starts a frame: makes the font and the plain tiles for a background of `bg_shade`. The game's own tiles stay,
    /// unless the last frame found no room and there are tiles that it did not use.
    pub fn ensure_base_tiles(&mut self, bg_shade: Shade) {
        if self.tiles.len() < TILE_DYNAMIC_BASE {
            self.tiles.resize(TILE_DYNAMIC_BASE, Tile2bpp::default());
        } else if core::mem::take(&mut self.missed) && self.used.contains(&false) {
            self.tiles.truncate(TILE_DYNAMIC_BASE);
            self.tiles_generation = self.tiles_generation.wrapping_add(1).max(1);
        }
        self.used.fill(false);
        if self.font_bg == Some(bg_shade) {
            return;
        }
        self.tiles[0] = solid_tile(0);
        self.tiles[1] = solid_tile(1);
        self.tiles[2] = solid_tile(2);
        self.tiles[3] = solid_tile(3);
        self.tiles[usize::from(TILE_OAM_SOLID_1)] = solid_tile(1);
        self.tiles[usize::from(TILE_OAM_SOLID_2)] = solid_tile(2);
        self.tiles[usize::from(TILE_OAM_SOLID_3)] = solid_tile(3);
        self.tiles[usize::from(TILE_OAM_CIRCLE_1)] = circle_sprite_tile(1);
        self.tiles[usize::from(TILE_OAM_CIRCLE_2)] = circle_sprite_tile(2);
        self.tiles[usize::from(TILE_OAM_CIRCLE_3)] = circle_sprite_tile(3);

        let ink = bg_shade.contrast_ink();
        for code in 32u8..=126u8 {
            self.tiles[usize::from(code)] = glyph_tile(code as char, ink, bg_shade);
        }
        self.font_bg = Some(bg_shade);
        self.tiles_generation = self.tiles_generation.wrapping_add(1).max(1);
    }

    /// Allocates or deduplicates a custom 2bpp tile in slots `128..256`. A new tile goes behind the others, which does
    /// not change `tiles_generation`.
    pub fn intern_tile(&mut self, tile: Tile2bpp) -> Option<u8> {
        if let Some(pos) = self.tiles[TILE_DYNAMIC_BASE..]
            .iter()
            .position(|existing| *existing == tile)
        {
            self.used[pos] = true;
            return Some((TILE_DYNAMIC_BASE + pos) as u8);
        }
        if self.tiles.len() >= MAX_VRAM_TILES {
            self.missed = true;
            return None;
        }
        let idx = self.tiles.len() as u8;
        self.used[self.tiles.len() - TILE_DYNAMIC_BASE] = true;
        self.tiles.push(tile);
        Some(idx)
    }

    /// Serializes this PPU + APU frame into the fixed `ABI_BYTES` wire buffer.
    pub fn write_abi(&self, out: &mut [u8]) {
        let mut force_tiles = 0u8;
        self.write_abi_delta(&mut force_tiles, out);
    }

    /// Serializes header, APU, BG map, and OAM every frame. Writes the 4 KiB tile table only when
    /// `self.tiles_generation != *prev_tiles_gen`, and else the tiles that are new since the last call, which `out`
    /// has to be from.
    pub fn write_abi_delta(&self, prev_tiles_gen: &mut u8, out: &mut [u8]) {
        assert!(
            out.len() >= ABI_BYTES,
            "ABI buffer too small: {} < {}",
            out.len(),
            ABI_BYTES
        );
        out[0..4].copy_from_slice(&ABI_MAGIC);
        out[4] = self.lcdc;
        out[5] = self.bgp;
        out[6] = self.obp0;
        out[7] = self.obp1;
        out[8] = self.scx;
        out[9] = self.scy;
        out[10] = self.wx;
        out[11] = self.wy;
        let sent = usize::from(u16::from_le_bytes([out[12], out[13]]));
        let count = (self.tiles.len().min(MAX_VRAM_TILES)) as u16;
        out[12..14].copy_from_slice(&count.to_le_bytes());
        out[14] = self.bg_generation;
        out[15] = self.tiles_generation;
        out[ABI_OFFSET_APU..ABI_OFFSET_APU + ApuState::WIRE_BYTES]
            .copy_from_slice(&self.apu.to_bytes());
        out[ABI_OFFSET_BG_MAP..ABI_OFFSET_BG_MAP + BG_MAP_LEN].copy_from_slice(&self.bg_map);
        for (i, sp) in self.oam.iter().enumerate() {
            let base = ABI_OFFSET_OAM + i * 4;
            out[base] = sp.y;
            out[base + 1] = sp.x;
            out[base + 2] = sp.tile;
            out[base + 3] = sp.flags;
        }
        let first = if *prev_tiles_gen == self.tiles_generation {
            sent
        } else {
            out[ABI_OFFSET_TILES..ABI_BYTES].fill(0);
            *prev_tiles_gen = self.tiles_generation;
            0
        };
        let slots = out[ABI_OFFSET_TILES..ABI_BYTES].chunks_exact_mut(TILE_BYTES);
        for (slot, tile) in slots.zip(&self.tiles).skip(first) {
            slot.copy_from_slice(tile.as_bytes());
        }
    }

    /// Deserializes a `PpuState` from an `ABI_BYTES` wire buffer.
    pub fn read_abi(wire: &[u8]) -> Option<PpuState> {
        if wire.len() < ABI_BYTES || wire[0..4] != ABI_MAGIC {
            return None;
        }
        let tile_count = u16::from_le_bytes([wire[12], wire[13]]) as usize;
        if tile_count > MAX_VRAM_TILES {
            return None;
        }
        let apu =
            ApuState::from_bytes(&wire[ABI_OFFSET_APU..ABI_OFFSET_APU + ApuState::WIRE_BYTES])?;
        let mut bg_map = [0u8; BG_MAP_LEN];
        bg_map.copy_from_slice(&wire[ABI_OFFSET_BG_MAP..ABI_OFFSET_BG_MAP + BG_MAP_LEN]);
        let mut oam = [OamSprite::default(); MAX_OAM_SPRITES];
        for (i, sp) in oam.iter_mut().enumerate() {
            let base = ABI_OFFSET_OAM + i * 4;
            *sp = OamSprite {
                y: wire[base],
                x: wire[base + 1],
                tile: wire[base + 2],
                flags: wire[base + 3],
            };
        }
        let mut tiles = Vec::with_capacity(tile_count);
        for i in 0..tile_count {
            let base = ABI_OFFSET_TILES + i * TILE_BYTES;
            let mut bytes = [0u8; TILE_BYTES];
            bytes.copy_from_slice(&wire[base..base + TILE_BYTES]);
            tiles.push(Tile2bpp(bytes));
        }
        Some(PpuState {
            lcdc: wire[4],
            bgp: wire[5],
            obp0: wire[6],
            obp1: wire[7],
            scx: wire[8],
            scy: wire[9],
            wx: wire[10],
            wy: wire[11],
            bg_generation: wire[14],
            tiles_generation: wire[15],
            bg_map,
            oam,
            apu,
            tiles,
            font_bg: None,
            used: [false; MAX_VRAM_TILES - TILE_DYNAMIC_BASE],
            missed: false,
        })
    }
}

/// Maps [`Shade`] to `(tile_pixel_index, oam_palette_flag)` under `obp0 = 0xE0` and `obp1 = 0xD4`.
const fn shade_to_oam_color(shade: Shade) -> (u8, u8) {
    match shade {
        Shade::Lightest => (1, 0),
        Shade::Light => (1, OAM_FLAG_PALETTE1),
        Shade::Dark => (2, 0),
        Shade::Darkest => (3, 0),
    }
}

/// Projects a Linterna [`DrawList`] onto DMG background tiles and 40 hardware OAM sprites.
pub fn project_draw_list(
    list: &DrawList,
    view: View,
    background: Option<Color>,
    ppu: &mut PpuState,
) {
    project_draw_list_with_screen(list, [SCREEN_WIDTH, SCREEN_HEIGHT], view, background, ppu);
}

/// Projects a [`DrawList`] declared for `virtual_screen` onto the `160x144` DMG PPU.
pub fn project_draw_list_with_screen(
    list: &DrawList,
    virtual_screen: [u16; 2],
    view: View,
    background: Option<Color>,
    ppu: &mut PpuState,
) {
    let mut base_shade = background
        .and_then(Shade::from_color)
        .unwrap_or(Shade::Lightest);

    // Detect if the draw list starts with a full-screen Fill or large arena Rect so font contrast matches.
    for (idx, (_, _, item)) in list.items().iter().enumerate() {
        let space = list.space(idx);
        match item {
            DrawItem::Fill { half, color, .. } => {
                if let Some(shade) = Shade::from_rgba(*color) {
                    let [w, h] = extent_px(*half, space, virtual_screen, view);
                    if w >= 120 && h >= 100 {
                        base_shade = shade;
                        break;
                    }
                }
            }
            DrawItem::Rect { half, color, .. } => {
                if let Some(shade) = Shade::from_color(*color) {
                    let [w, h] = extent_px(*half, space, virtual_screen, view);
                    if w >= 120 && h >= 100 {
                        base_shade = shade;
                        break;
                    }
                }
            }
            _ => {}
        }
    }

    ppu.ensure_base_tiles(base_shade);
    ppu.bg_map.fill(base_shade as u8);
    ppu.oam.fill(OamSprite::default());
    ppu.scx = 0;
    ppu.scy = 0;
    ppu.bg_generation = ppu.bg_generation.wrapping_add(1).max(1);

    let mut oam_used = 0usize;

    // Preserve Linterna draw order: World items first (by layer, then order), then Screen items.
    for target_space in [Space::World, Space::Screen] {
        let mut indices: Vec<(i8, usize)> = list
            .items()
            .iter()
            .enumerate()
            .filter(|(i, _)| list.space(*i) == target_space)
            .map(|(i, (_, _, item))| (item_layer(item), i))
            .collect();
        indices.sort_by_key(|&(layer, i)| (layer, i));

        for (_, idx) in indices {
            let item = &list.items()[idx].2;
            match item {
                DrawItem::Fill {
                    center,
                    half,
                    shape,
                    color,
                    ..
                } => {
                    let Some(shade) = Shade::from_rgba(*color) else {
                        continue;
                    };
                    let [cx, cy] = pos_px(*center, target_space, virtual_screen, view);
                    let [w, h] = extent_px(*half, target_space, virtual_screen, view);
                    if *shape == FillShape::Ellipse
                        && w <= 16
                        && h <= 16
                        && oam_used < MAX_OAM_SPRITES
                    {
                        emit_shape_oam(ppu, &mut oam_used, cx, cy, w, h, shade, true);
                    } else {
                        stamp_bg_rect(ppu, cx - w / 2, cy - h / 2, w, h, shade);
                    }
                }
                DrawItem::Rect {
                    center,
                    half,
                    color,
                }
                | DrawItem::RectEx {
                    center,
                    half,
                    color,
                    ..
                } => {
                    let Some(shade) = Shade::from_color(*color) else {
                        continue;
                    };
                    let [cx, cy] = pos_px(*center, target_space, virtual_screen, view);
                    let [w, h] = extent_px(*half, target_space, virtual_screen, view);
                    if w <= 16 && h <= 16 && oam_used < MAX_OAM_SPRITES {
                        emit_shape_oam(
                            ppu,
                            &mut oam_used,
                            cx,
                            cy,
                            w.max(4),
                            h.max(4),
                            shade,
                            false,
                        );
                    } else {
                        stamp_bg_rect(ppu, cx - w / 2, cy - h / 2, w, h, shade);
                    }
                }
                DrawItem::Circle {
                    center,
                    radius,
                    color,
                } => {
                    let Some(shade) = Shade::from_color(*color) else {
                        continue;
                    };
                    let [cx, cy] = pos_px(*center, target_space, virtual_screen, view);
                    let half = Vec2Fx::new(*radius, *radius);
                    let [w, h] = extent_px(half, target_space, virtual_screen, view);
                    if w <= 16 && h <= 16 && oam_used < MAX_OAM_SPRITES {
                        emit_shape_oam(ppu, &mut oam_used, cx, cy, w.max(4), h.max(4), shade, true);
                    } else {
                        stamp_bg_rect(ppu, cx - w / 2, cy - h / 2, w, h, shade);
                    }
                }
                DrawItem::Sprite {
                    center,
                    half,
                    sprite,
                    frame,
                    flip_x,
                    tint,
                    ..
                } => {
                    let Some(shade) = Shade::from_color(*tint) else {
                        continue;
                    };
                    let [cx, cy] = pos_px(*center, target_space, virtual_screen, view);
                    let [w, h] = extent_px(*half, target_space, virtual_screen, view);
                    emit_atlas_or_box_oam(
                        ppu,
                        &mut oam_used,
                        *sprite,
                        *frame,
                        cx,
                        cy,
                        w.max(8),
                        h.max(8),
                        *flip_x,
                        false,
                        shade,
                    );
                }
                DrawItem::SpriteEx {
                    center,
                    half,
                    sprite,
                    frame,
                    flip_x,
                    flip_y,
                    tint,
                    ..
                } => {
                    let Some(shade) = Shade::from_color(*tint) else {
                        continue;
                    };
                    let [cx, cy] = pos_px(*center, target_space, virtual_screen, view);
                    let [w, h] = extent_px(*half, target_space, virtual_screen, view);
                    emit_atlas_or_box_oam(
                        ppu,
                        &mut oam_used,
                        *sprite,
                        *frame,
                        cx,
                        cy,
                        w.max(8),
                        h.max(8),
                        *flip_x,
                        *flip_y,
                        shade,
                    );
                }
                DrawItem::SpriteRect {
                    center, half, tint, ..
                } => {
                    let Some(shade) = Shade::from_color(*tint) else {
                        continue;
                    };
                    let [cx, cy] = pos_px(*center, target_space, virtual_screen, view);
                    let [w, h] = extent_px(*half, target_space, virtual_screen, view);
                    if w <= 16 && h <= 16 && oam_used < MAX_OAM_SPRITES {
                        emit_shape_oam(
                            ppu,
                            &mut oam_used,
                            cx,
                            cy,
                            w.max(4),
                            h.max(4),
                            shade,
                            false,
                        );
                    } else {
                        stamp_bg_rect(ppu, cx - w / 2, cy - h / 2, w, h, shade);
                    }
                }
                DrawItem::Number { pos, value, .. } => {
                    let [px, py] = pos_px(*pos, target_space, virtual_screen, view);
                    let digits = format_u32(*value);
                    stamp_bg_text(ppu, px, py - 4, &digits, Align::Center);
                }
                DrawItem::Text {
                    pos, text, align, ..
                }
                | DrawItem::StyledText {
                    pos, text, align, ..
                } => {
                    let [px, py] = pos_px(*pos, target_space, virtual_screen, view);
                    stamp_bg_text(ppu, px, py, text, *align);
                }
                _ => {}
            }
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

fn pos_px(pos: WorldPos, space: Space, virtual_screen: [u16; 2], view: View) -> [i32; 2] {
    let origin = WorldPos::from_units(Fx::ZERO, Fx::ZERO);
    match space {
        Space::World => {
            let rel = pos - view.center;
            let hh = view.half_height.raw().max(1) as i64;
            let half_h_px = i64::from(SCREEN_HEIGHT) / 2;
            let dx = ((i64::from(rel.x.raw()) * half_h_px) / hh) as i32;
            let dy = ((i64::from(rel.y.raw()) * half_h_px) / hh) as i32;
            [
                i32::from(SCREEN_WIDTH) / 2 + dx,
                i32::from(SCREEN_HEIGHT) / 2 - dy,
            ]
        }
        Space::Screen => {
            let raw = pos - origin;
            let x_units = raw.x.raw() >> 16;
            let y_units = raw.y.raw() >> 16;
            let vw = i32::from(virtual_screen[0].max(1));
            let vh = i32::from(virtual_screen[1].max(1));
            if vw == i32::from(SCREEN_WIDTH) && vh == i32::from(SCREEN_HEIGHT) {
                [x_units, y_units]
            } else {
                // Virtual screen items outside 160x144 use `SCREEN_SIZE` (1280x720) or `virtual_screen`.
                let src_w = if x_units > vw { SCREEN_SIZE[0] } else { vw };
                let src_h = if y_units > vh { SCREEN_SIZE[1] } else { vh };
                [
                    (x_units * i32::from(SCREEN_WIDTH)) / src_w.max(1),
                    (y_units * i32::from(SCREEN_HEIGHT)) / src_h.max(1),
                ]
            }
        }
    }
}

fn extent_px(half: Vec2Fx, space: Space, virtual_screen: [u16; 2], view: View) -> [i32; 2] {
    match space {
        Space::World => {
            let hh = view.half_height.raw().max(1) as i64;
            let full_h = i64::from(SCREEN_HEIGHT);
            let w = ((i64::from(half.x.raw().abs()) * full_h) / hh) as i32;
            let h = ((i64::from(half.y.raw().abs()) * full_h) / hh) as i32;
            [w.max(1), h.max(1)]
        }
        Space::Screen => {
            let w_units = (half.x.raw().abs() * 2) >> 16;
            let h_units = (half.y.raw().abs() * 2) >> 16;
            let vw = i32::from(virtual_screen[0].max(1));
            let vh = i32::from(virtual_screen[1].max(1));
            if vw == i32::from(SCREEN_WIDTH) && vh == i32::from(SCREEN_HEIGHT) {
                [w_units.max(1), h_units.max(1)]
            } else {
                let src_w = if w_units > vw { SCREEN_SIZE[0] } else { vw };
                let src_h = if h_units > vh { SCREEN_SIZE[1] } else { vh };
                [
                    ((w_units * i32::from(SCREEN_WIDTH)) / src_w.max(1)).max(1),
                    ((h_units * i32::from(SCREEN_HEIGHT)) / src_h.max(1)).max(1),
                ]
            }
        }
    }
}

fn stamp_bg_rect(ppu: &mut PpuState, x0: i32, y0: i32, w: i32, h: i32, shade: Shade) {
    let c0 = (x0.max(0) / 8).clamp(0, 19) as usize;
    let r0 = (y0.max(0) / 8).clamp(0, 17) as usize;
    let c1 = ((x0 + w + 7).max(0) / 8).clamp(0, 20) as usize;
    let r1 = ((y0 + h + 7).max(0) / 8).clamp(0, 18) as usize;
    let tile = shade as u8;
    for r in r0..r1 {
        for c in c0..c1 {
            ppu.bg_map[r * BG_MAP_COLS + c] = tile;
        }
    }
}

fn stamp_bg_text(ppu: &mut PpuState, px: i32, py: i32, text: &str, align: Align) {
    let row = (py.div_euclid(8)).clamp(0, 17) as usize;
    for (line_idx, line) in text.lines().enumerate() {
        let r = row + line_idx;
        if r >= 18 {
            break;
        }
        let chars: Vec<char> = line.chars().collect();
        let width_px = (chars.len() as i32) * 8;
        let start_x = match align {
            Align::Left => px,
            Align::Center => px - width_px / 2,
            Align::Right => px - width_px,
        };
        let start_col = start_x.div_euclid(8);
        for (i, ch) in chars.into_iter().enumerate() {
            let col = start_col + (i as i32);
            if !(0..20).contains(&col) {
                continue;
            }
            let code = if ch.is_ascii() && (32..=126).contains(&(ch as u8)) {
                let b = ch as u8;
                if b.is_ascii_lowercase() { b - 32 } else { b }
            } else {
                b'?'
            };
            if code >= TILE_ASCII_BASE {
                ppu.bg_map[r * BG_MAP_COLS + (col as usize)] = code;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_shape_oam(
    ppu: &mut PpuState,
    oam_used: &mut usize,
    cx: i32,
    cy: i32,
    w: i32,
    h: i32,
    shade: Shade,
    circle: bool,
) {
    let (color_idx, pal_flag) = shade_to_oam_color(shade);
    let base_tile = match (circle, color_idx) {
        (false, 1) => TILE_OAM_SOLID_1,
        (false, 2) => TILE_OAM_SOLID_2,
        (false, _) => TILE_OAM_SOLID_3,
        (true, 1) => TILE_OAM_CIRCLE_1,
        (true, 2) => TILE_OAM_CIRCLE_2,
        (true, _) => TILE_OAM_CIRCLE_3,
    };
    let cols = if w > 10 { 2 } else { 1 };
    let rows = if h > 10 { 2 } else { 1 };
    let left = cx - (cols * 8) / 2;
    let top = cy - (rows * 8) / 2;
    for ry in 0..rows {
        for rx in 0..cols {
            if *oam_used >= MAX_OAM_SPRITES {
                return;
            }
            let sx = left + rx * 8 + 8;
            let sy = top + ry * 8 + 16;
            if (1..168).contains(&sx) && (1..160).contains(&sy) {
                ppu.oam[*oam_used] = OamSprite {
                    y: sy as u8,
                    x: sx as u8,
                    tile: base_tile,
                    flags: pal_flag,
                };
                *oam_used += 1;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_atlas_or_box_oam(
    ppu: &mut PpuState,
    oam_used: &mut usize,
    sprite: SpriteId,
    frame: u16,
    cx: i32,
    cy: i32,
    w: i32,
    h: i32,
    flip_x: bool,
    flip_y: bool,
    shade: Shade,
) {
    if let Some(rect) = sprite.rect(frame)
        && let Some(&page_bytes) = sprite.atlas().pages.get(usize::from(rect.page))
        && let Some(bit_page) = BitPage::read(page_bytes)
        && *oam_used < MAX_OAM_SPRITES
    {
        let (white_idx, pal_flag) = shade_to_oam_color(Shade::Lightest);
        let mut pixels = [[0u8; 8]; 8];
        for (py, row) in pixels.iter_mut().enumerate() {
            let sy = usize::from(rect.y) + (py * usize::from(rect.h.max(1))) / 8;
            let row_bytes = bit_page.row(sy as u32);
            for (px, cell) in row.iter_mut().enumerate() {
                let sx = usize::from(rect.x) + (px * usize::from(rect.w.max(1))) / 8;
                let bit = |half: usize| -> u8 {
                    row_bytes
                        .get(sx / 32 * 8 + half + (sx % 32) / 8)
                        .map_or(0, |b| (b >> (7 - (sx % 8))) & 1)
                };
                let (shows, is_white) = (bit(0), bit(4));
                *cell = match (shows, is_white) {
                    (0, _) => 0,
                    (1, 0) => 3,
                    _ => white_idx,
                };
            }
        }
        if let Some(tile_id) = ppu.intern_tile(Tile2bpp::from_pixels(&pixels)) {
            let sx = cx - 4 + 8;
            let sy = cy - 4 + 16;
            if (1..168).contains(&sx) && (1..160).contains(&sy) {
                let mut flags = pal_flag;
                if flip_x {
                    flags |= OAM_FLAG_FLIP_X;
                }
                if flip_y {
                    flags |= OAM_FLAG_FLIP_Y;
                }
                ppu.oam[*oam_used] = OamSprite {
                    y: sy as u8,
                    x: sx as u8,
                    tile: tile_id,
                    flags,
                };
                *oam_used += 1;
                return;
            }
        }
    }
    emit_shape_oam(ppu, oam_used, cx, cy, w.min(16), h.min(16), shade, false);
}

fn format_u32(mut n: u32) -> String {
    if n == 0 {
        return String::from("0");
    }
    let mut buf = [0u8; 10];
    let mut i = buf.len();
    while n > 0 {
        i -= 1;
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
    }
    String::from_utf8_lossy(&buf[i..]).into_owned()
}

/// Renders a [`PpuState`] to an exact `160 x 144` RGBA byte buffer using DMG PPU scanline rules.
pub fn render_rgba(ppu: &PpuState, palette: PaletteKind) -> Vec<u8> {
    let w = usize::from(SCREEN_WIDTH);
    let h = usize::from(SCREEN_HEIGHT);
    let mut out = vec![0u8; w * h * 4];

    if (ppu.lcdc & 0x80) == 0 {
        let off = palette.rgba(Shade::Lightest);
        for pixel in out.chunks_exact_mut(4) {
            pixel.copy_from_slice(&off);
        }
        return out;
    }

    let bg_enabled = (ppu.lcdc & 0x01) != 0;
    let obj_enabled = (ppu.lcdc & 0x02) != 0;
    let obj_tall = (ppu.lcdc & 0x04) != 0;
    let sprite_h: i32 = if obj_tall { 16 } else { 8 };

    let map_pal = |reg: u8, color_id: u8| -> Shade {
        Shade::from_bits((reg >> ((color_id & 0b11) * 2)) & 0b11)
    };

    for y in 0..h {
        let mut bg_color_ids = [0u8; SCREEN_WIDTH as usize];
        for (x, bg_cid) in bg_color_ids.iter_mut().enumerate() {
            let color_id = if bg_enabled {
                let wx = usize::from(ppu.scx.wrapping_add(x as u8));
                let wy = usize::from(ppu.scy.wrapping_add(y as u8));
                let tile_col = (wx / 8) & 31;
                let tile_row = (wy / 8) & 31;
                let tile_id = usize::from(ppu.bg_map[tile_row * BG_MAP_COLS + tile_col]);
                ppu.tiles
                    .get(tile_id)
                    .map_or(0, |t| t.pixel(wx & 7, wy & 7))
            } else {
                0
            };
            *bg_cid = color_id;
            let shade = map_pal(ppu.bgp, color_id);
            let rgba = palette.rgba(shade);
            let dst = (y * w + x) * 4;
            out[dst..dst + 4].copy_from_slice(&rgba);
        }

        if !obj_enabled {
            continue;
        }

        // DMG OAM scan: up to 10 sprites per scanline, lower X has higher priority (ties broken by lower OAM index).
        let mut line_sprites: Vec<(usize, OamSprite)> = Vec::with_capacity(10);
        for (idx, &sp) in ppu.oam.iter().enumerate() {
            let top = i32::from(sp.y) - 16;
            let sy = (y as i32) - top;
            if (0..sprite_h).contains(&sy) {
                line_sprites.push((idx, sp));
                if line_sprites.len() == 10 {
                    break;
                }
            }
        }
        // Paint from lowest priority to highest priority so highest priority overwrites last.
        line_sprites.sort_by_key(|&(idx, sp)| (sp.x, idx));
        for &(_, sp) in line_sprites.iter().rev() {
            let top = i32::from(sp.y) - 16;
            let left = i32::from(sp.x) - 8;
            let mut row = (y as i32) - top;
            if (sp.flags & OAM_FLAG_FLIP_Y) != 0 {
                row = (sprite_h - 1) - row;
            }
            let (tile_idx, tile_y) = if obj_tall {
                let base = sp.tile & 0xFE;
                if row < 8 {
                    (usize::from(base), row as usize)
                } else {
                    (usize::from(base + 1), (row - 8) as usize)
                }
            } else {
                (usize::from(sp.tile), row as usize)
            };
            let Some(tile) = ppu.tiles.get(tile_idx) else {
                continue;
            };
            let pal_reg = if (sp.flags & OAM_FLAG_PALETTE1) != 0 {
                ppu.obp1
            } else {
                ppu.obp0
            };
            let behind_bg = (sp.flags & OAM_FLAG_BG_PRIORITY) != 0;

            for px in 0..8i32 {
                let sx = left + px;
                if !(0..(w as i32)).contains(&sx) {
                    continue;
                }
                let tile_x = if (sp.flags & OAM_FLAG_FLIP_X) != 0 {
                    (7 - px) as usize
                } else {
                    px as usize
                };
                let cid = tile.pixel(tile_x, tile_y);
                if cid == 0 {
                    continue;
                }
                let ux = sx as usize;
                if behind_bg && bg_color_ids[ux] != 0 {
                    continue;
                }
                let shade = map_pal(pal_reg, cid);
                let rgba = palette.rgba(shade);
                let dst = (y * w + ux) * 4;
                out[dst..dst + 4].copy_from_slice(&rgba);
            }
        }
    }
    out
}
