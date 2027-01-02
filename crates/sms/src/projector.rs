//! Projects a Linterna [`DrawList`] onto Sega Master System Mode-4 VDP structures (`CRAM`, 4bpp tiles, Name Table, SAT).

use crate::font::glyph_8x8;
use crate::vdp::{
    MAX_SPRITES, NAME_TABLE_COLS, NAME_TABLE_VISIBLE_ROWS, SCREEN_HEIGHT, SCREEN_WIDTH, VdpFrame,
    encode_tile, rgb_to_cram,
};
use alloc::string::String;
use alloc::vec::Vec;
use fixed::{CHUNK_SHIFT, Fx, Vec2Fx, WorldPos};
use game::one_bit::BitPage;
use game::text::Align;
use game::{Color, DrawItem, DrawList, FillShape, Rgba, Space, SpriteId, TextEffect, View};

const FAR_CHUNKS: i64 = 1 << 12;

#[derive(Clone, Copy)]
struct AxisMap {
    mul: i64,
    div: i64,
    chunk: i32,
    rest: i64,
    origin: i64,
    flip: bool,
}

impl AxisMap {
    fn world(center: (i32, Fx), size: i64, per: i64, units: i64, flip: bool) -> AxisMap {
        let rest = if center.0 == 0 {
            0
        } else {
            let start = (i128::from(center.0) << CHUNK_SHIFT) * i128::from(per);
            let units_128 = i128::from(units.max(1));
            start.rem_euclid(units_128) as i64
        };
        let mut axis = AxisMap {
            mul: per,
            div: units.max(1),
            chunk: center.0,
            rest,
            origin: 0,
            flip,
        };
        let cam = axis.count(center.0, i64::from(center.1.raw()));
        axis.origin = size / 2 + if flip { cam } else { -cam };
        axis
    }

    fn screen(target_px: i64, virtual_px: i64) -> AxisMap {
        if target_px == virtual_px.max(1) {
            // Fast 1:1 native screen path (mul = 1, div = Fx::ONE = 65536 -> shift instead of 64-bit div_euclid!).
            return AxisMap {
                mul: 1,
                div: i64::from(Fx::ONE.raw()),
                chunk: 0,
                rest: 0,
                origin: 0,
                flip: false,
            };
        }
        AxisMap {
            mul: target_px,
            div: virtual_px.max(1) * i64::from(Fx::ONE.raw()),
            chunk: 0,
            rest: 0,
            origin: 0,
            flip: false,
        }
    }

    fn count(&self, chunk: i32, raw: i64) -> i64 {
        let chunks = (i64::from(chunk) - i64::from(self.chunk)).clamp(-FAR_CHUNKS, FAR_CHUNKS);
        let scaled = (chunks << CHUNK_SHIFT) + raw;
        if self.mul == 1 && self.div == 65_536 {
            return (scaled + 32_768) >> 16;
        }
        let at = self.rest + scaled * self.mul;
        (at * 2 + self.div).div_euclid(self.div * 2)
    }

    fn at(&self, chunk: i32, raw: i64) -> i32 {
        let count = self.count(chunk, raw);
        let px = self.origin + if self.flip { -count } else { count };
        px.clamp(-(1 << 20), 1 << 20) as i32
    }
}

#[derive(Clone, Copy)]
struct SpaceMap([AxisMap; 2]);

impl SpaceMap {
    fn world(view: &View) -> SpaceMap {
        let (w, h) = (SCREEN_WIDTH as i64, SCREEN_HEIGHT as i64);
        let c = view.center.rebase();
        let units = (2 * i64::from(view.half_height.raw())).max(1);
        SpaceMap([
            AxisMap::world((c.chunk[0], c.local[0]), w, h, units, false),
            AxisMap::world((c.chunk[1], c.local[1]), h, h, units, true),
        ])
    }

    fn screen(virtual_size: [u16; 2]) -> SpaceMap {
        SpaceMap([
            AxisMap::screen(SCREEN_WIDTH as i64, i64::from(virtual_size[0].max(1))),
            AxisMap::screen(SCREEN_HEIGHT as i64, i64::from(virtual_size[1].max(1))),
        ])
    }

    fn point(&self, pos: &WorldPos) -> [i32; 2] {
        let p = pos.rebase();
        [
            self.0[0].at(p.chunk[0], i64::from(p.local[0].raw())),
            self.0[1].at(p.chunk[1], i64::from(p.local[1].raw())),
        ]
    }

    fn rect(&self, center: &WorldPos, half: Vec2Fx) -> [i32; 4] {
        let p = center.rebase();
        let hx = i64::from(half.x.raw()).abs();
        let hy = i64::from(half.y.raw()).abs();
        let x0 = self.0[0].at(p.chunk[0], i64::from(p.local[0].raw()) - hx);
        let x1 = self.0[0].at(p.chunk[0], i64::from(p.local[0].raw()) + hx);
        let ya = self.0[1].at(p.chunk[1], i64::from(p.local[1].raw()) - hy);
        let yb = self.0[1].at(p.chunk[1], i64::from(p.local[1].raw()) + hy);
        [x0.min(x1), ya.min(yb), x0.max(x1), ya.max(yb)]
    }

    fn radius_px(&self, r: Fx) -> i32 {
        let raw = i64::from(r.raw()).abs();
        let px = if self.0[0].mul == 1 && self.0[0].div == 65_536 {
            (raw + 32_768) >> 16
        } else {
            (raw * self.0[0].mul * 2 + self.0[0].div).div_euclid(self.0[0].div * 2)
        };
        px.clamp(0, 1024) as i32
    }
}

#[derive(Clone)]
struct PaletteAlloc {
    entries: [u8; 16],
    used: usize,
}

impl PaletteAlloc {
    fn new(backdrop: u8) -> PaletteAlloc {
        let mut entries = [0u8; 16];
        entries[0] = backdrop & 0x3F;
        PaletteAlloc { entries, used: 1 }
    }

    /// Allocates or finds an opaque palette slot `1..=15` for 6-bit CRAM color `cram`.
    fn alloc(&mut self, cram: u8) -> u8 {
        let c = cram & 0x3F;
        if let Some(pos) = self.entries[1..self.used].iter().position(|&e| e == c) {
            return (pos + 1) as u8;
        }
        if self.used < 16 {
            let slot = self.used;
            self.entries[slot] = c;
            self.used += 1;
            return slot as u8;
        }
        // Fallback: closest color by Manhattan distance in 2-bit R/G/B channels.
        let mut best_slot = 1u8;
        let mut best_dist = u32::MAX;
        for slot in 1..16 {
            let dist = cram_dist(self.entries[slot], c);
            if dist < best_dist {
                best_dist = dist;
                best_slot = slot as u8;
            }
        }
        best_slot
    }
}

fn cram_dist(a: u8, b: u8) -> u32 {
    let ar = i32::from(a & 3);
    let ag = i32::from((a >> 2) & 3);
    let ab = i32::from((a >> 4) & 3);
    let br = i32::from(b & 3);
    let bg = i32::from((b >> 2) & 3);
    let bb = i32::from((b >> 4) & 3);
    (ar - br).unsigned_abs() + (ag - bg).unsigned_abs() + (ab - bb).unsigned_abs()
}

/// Stateful Mode-4 frame projector converting Linterna [`DrawList`] scenes into [`VdpFrame`]s.
pub struct Projector {
    frame: VdpFrame,
    bg_pixels: Vec<u8>,
}

impl Default for Projector {
    fn default() -> Projector {
        Self::new()
    }
}

impl Projector {
    pub fn new() -> Projector {
        Projector {
            frame: VdpFrame::new(),
            bg_pixels: alloc::vec![0u8; SCREEN_WIDTH * SCREEN_HEIGHT],
        }
    }

    pub fn frame(&self) -> &VdpFrame {
        &self.frame
    }

    pub fn frame_mut(&mut self) -> &mut VdpFrame {
        &mut self.frame
    }

    /// Projects `list` onto a `256 x 192` Sega Master System Mode-4 [`VdpFrame`].
    pub fn project(
        &mut self,
        list: &DrawList,
        virtual_screen: [u16; 2],
        view: &View,
        background: Option<Color>,
    ) -> &VdpFrame {
        let bg_rgba = background.map_or(Rgba::rgb(10, 10, 12), Color::rgba);
        let backdrop = rgb_to_cram(bg_rgba.r, bg_rgba.g, bg_rgba.b);
        self.frame.clear(backdrop);
        self.bg_pixels.fill(0);

        let mut bg_pal = PaletteAlloc::new(backdrop);
        let mut sp_pal = PaletteAlloc::new(backdrop);
        let mut world_map: Option<SpaceMap> = None;
        let screen_map = SpaceMap::screen(virtual_screen);

        // Sort items stably by (space, layer, list_index): World first, then Screen; lower layers first.
        let mut order: Vec<(Space, i8, usize)> = list
            .items()
            .iter()
            .enumerate()
            .map(|(i, (_, _, item))| (list.space(i), item_layer(item), i))
            .collect();
        order.sort_by_key(|&(space, layer, idx)| (space, layer, idx));

        for &(space, _, idx) in &order {
            let map = match space {
                Space::World => world_map.get_or_insert_with(|| SpaceMap::world(view)),
                Space::Screen => &screen_map,
            };
            let clip = list.clip(idx).map(|c| {
                let x0 =
                    (i32::from(c.x) * SCREEN_WIDTH as i32) / i32::from(virtual_screen[0].max(1));
                let y0 =
                    (i32::from(c.y) * SCREEN_HEIGHT as i32) / i32::from(virtual_screen[1].max(1));
                let x1 = ((i32::from(c.x) + i32::from(c.w)) * SCREEN_WIDTH as i32)
                    / i32::from(virtual_screen[0].max(1));
                let y1 = ((i32::from(c.y) + i32::from(c.h)) * SCREEN_HEIGHT as i32)
                    / i32::from(virtual_screen[1].max(1));
                [x0, y0, x1, y1]
            });
            self.draw_item(&list.items()[idx].2, map, clip, &mut bg_pal, &mut sp_pal);
        }

        // Commit 16 BG + 16 Sprite CRAM entries.
        self.frame.cram[..16].copy_from_slice(&bg_pal.entries);
        self.frame.cram[16..32].copy_from_slice(&sp_pal.entries);

        // Pack 32 x 24 visible 8x8 BG cells into deduplicated Mode-4 4bpp tiles + Name Table entries!
        let mut solid_cache = [None::<u8>; 16];
        solid_cache[0] = Some(0);
        for ty in 0..NAME_TABLE_VISIBLE_ROWS {
            for tx in 0..NAME_TABLE_COLS {
                let base_off = (ty * 8) * SCREEN_WIDTH + tx * 8;
                let first = self.bg_pixels[base_off];
                let expected = [first; 8];
                let mut uniform = true;
                for py in 0..8 {
                    let row_off = base_off + py * SCREEN_WIDTH;
                    if self.bg_pixels[row_off..row_off + 8] != expected {
                        uniform = false;
                        break;
                    }
                }
                let word = if uniform {
                    let slot = usize::from(first & 0x0F);
                    let idx = match solid_cache[slot] {
                        Some(cached) => cached,
                        None => {
                            let made = self.frame.push_solid_tile(first);
                            solid_cache[slot] = Some(made);
                            made
                        }
                    };
                    u16::from(idx)
                } else {
                    let mut cell = [[0u8; 8]; 8];
                    for (py, dst_row) in cell.iter_mut().enumerate() {
                        let row_off = base_off + py * SCREEN_WIDTH;
                        dst_row.copy_from_slice(&self.bg_pixels[row_off..row_off + 8]);
                    }
                    let encoded = encode_tile(&cell);
                    match self.frame.intern_tile(encoded) {
                        Some(tile_idx) => u16::from(tile_idx),
                        None => u16::from(self.nearest_bg_tile(&cell)),
                    }
                };
                self.frame.name_table[ty * NAME_TABLE_COLS + tx] = word;
            }
        }
        self.frame.finalize_sat();
        &self.frame
    }

    fn nearest_bg_tile(&self, cell: &[[u8; 8]; 8]) -> u8 {
        // Choose solid/dominant color fallback if all 256 VRAM tile slots are full.
        let mut counts = [0u8; 16];
        for row in cell {
            for &c in row {
                counts[usize::from(c & 0x0F)] += 1;
            }
        }
        let mut best_c = 0usize;
        for c in 1..16 {
            if counts[c] > counts[best_c] {
                best_c = c;
            }
        }
        let solid = encode_tile(&[[best_c as u8; 8]; 8]);
        self.frame
            .tiles
            .iter()
            .position(|t| *t == solid)
            .map_or(0, |i| i as u8)
    }

    fn draw_item(
        &mut self,
        item: &DrawItem,
        map: &SpaceMap,
        clip: Option<[i32; 4]>,
        bg_pal: &mut PaletteAlloc,
        sp_pal: &mut PaletteAlloc,
    ) {
        match item {
            DrawItem::Rect {
                center,
                half,
                color,
            } => {
                let rgba = color.rgba();
                if rgba.a == 0 {
                    return;
                }
                let box_px = map.rect(center, *half);
                self.emit_shape(box_px, FillShape::Rect, rgba, clip, bg_pal, sp_pal);
            }
            DrawItem::RectEx {
                center,
                half,
                scale,
                color,
                ..
            } => {
                let rgba = color.rgba();
                if rgba.a == 0 {
                    return;
                }
                let scaled = Vec2Fx::new(half.x * scale.x, half.y * scale.y);
                let box_px = map.rect(center, scaled);
                self.emit_shape(box_px, FillShape::Rect, rgba, clip, bg_pal, sp_pal);
            }
            DrawItem::Circle {
                center,
                radius,
                color,
            } => {
                let rgba = color.rgba();
                if rgba.a == 0 {
                    return;
                }
                let [cx, cy] = map.point(center);
                let r = map.radius_px(*radius).max(1);
                let box_px = [cx - r, cy - r, cx + r, cy + r];
                self.emit_shape(box_px, FillShape::Ellipse, rgba, clip, bg_pal, sp_pal);
            }
            DrawItem::Fill {
                center,
                half,
                shape,
                color,
                ..
            } => {
                if color.a == 0 {
                    return;
                }
                let box_px = map.rect(center, *half);
                self.emit_shape(box_px, *shape, *color, clip, bg_pal, sp_pal);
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
                let rgba = tint.rgba();
                if rgba.a == 0 {
                    return;
                }
                let box_px = map.rect(center, *half);
                self.emit_sprite_item(
                    box_px, *sprite, *frame, *flip_x, false, rgba, clip, bg_pal, sp_pal,
                );
            }
            DrawItem::SpriteRect {
                center,
                half,
                sprite,
                frame,
                flip_x,
                tint,
                ..
            } => {
                let rgba = tint.rgba();
                if rgba.a == 0 {
                    return;
                }
                let box_px = map.rect(center, *half);
                self.emit_sprite_item(
                    box_px, *sprite, *frame, *flip_x, false, rgba, clip, bg_pal, sp_pal,
                );
            }
            DrawItem::SpriteEx {
                center,
                half,
                scale,
                sprite,
                frame,
                flip_x,
                flip_y,
                tint,
                ..
            } => {
                let rgba = tint.rgba();
                if rgba.a == 0 {
                    return;
                }
                let scaled = Vec2Fx::new(half.x * scale.x, half.y * scale.y);
                let box_px = map.rect(center, scaled);
                self.emit_sprite_item(
                    box_px, *sprite, *frame, *flip_x, *flip_y, rgba, clip, bg_pal, sp_pal,
                );
            }
            DrawItem::Number {
                pos, value, color, ..
            } => {
                let rgba = color.rgba();
                if rgba.a == 0 {
                    return;
                }
                let text = format_u32(*value);
                let [cx, cy] = map.point(pos);
                let w = (text.len() as i32) * 8;
                let pal_idx = bg_pal.alloc(rgb_to_cram(rgba.r, rgba.g, rgba.b));
                self.stamp_text(&text, cx - w / 2, cy - 4, pal_idx, clip);
            }
            DrawItem::Text {
                pos,
                text,
                color,
                align,
                ..
            } => {
                let rgba = color.rgba();
                if rgba.a == 0 {
                    return;
                }
                let [px, py] = map.point(pos);
                let pal_idx = bg_pal.alloc(rgb_to_cram(rgba.r, rgba.g, rgba.b));
                self.stamp_aligned_text(text, px, py, *align, pal_idx, clip);
            }
            DrawItem::StyledText {
                pos,
                text,
                color,
                align,
                effect,
                ..
            } => {
                let rgba = color.rgba();
                if rgba.a == 0 {
                    return;
                }
                let [px, py] = map.point(pos);
                match effect {
                    TextEffect::Shadow {
                        color: sc,
                        offset: [ox, oy],
                    } => {
                        let srgba = sc.rgba();
                        if srgba.a > 0 {
                            let s_idx = bg_pal.alloc(rgb_to_cram(srgba.r, srgba.g, srgba.b));
                            self.stamp_aligned_text(
                                text,
                                px + i32::from(*ox),
                                py + i32::from(*oy),
                                *align,
                                s_idx,
                                clip,
                            );
                        }
                    }
                    TextEffect::Outline { color: oc, .. } => {
                        let orgba = oc.rgba();
                        if orgba.a > 0 {
                            let o_idx = bg_pal.alloc(rgb_to_cram(orgba.r, orgba.g, orgba.b));
                            for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                                self.stamp_aligned_text(
                                    text,
                                    px + dx,
                                    py + dy,
                                    *align,
                                    o_idx,
                                    clip,
                                );
                            }
                        }
                    }
                }
                let pal_idx = bg_pal.alloc(rgb_to_cram(rgba.r, rgba.g, rgba.b));
                self.stamp_aligned_text(text, px, py, *align, pal_idx, clip);
            }
            _ => {}
        }
    }

    fn emit_shape(
        &mut self,
        box_px: [i32; 4],
        shape: FillShape,
        rgba: Rgba,
        clip: Option<[i32; 4]>,
        bg_pal: &mut PaletteAlloc,
        sp_pal: &mut PaletteAlloc,
    ) {
        let [x0, y0, x1, y1] = box_px;
        let (w, h) = ((x1 - x0).max(1), (y1 - y0).max(1));
        let cram = rgb_to_cram(rgba.r, rgba.g, rgba.b);
        // Compact shapes (<= 16x16) on screen become genuine hardware SAT sprites!
        if clip.is_none()
            && w <= 16
            && h <= 16
            && x0 >= 0
            && y0 >= 0
            && x0 < SCREEN_WIDTH as i32
            && y0 < SCREEN_HEIGHT as i32
        {
            let cols = ((w + 7) / 8) as usize;
            let rows = ((h + 7) / 8) as usize;
            if usize::from(self.frame.sprite_count) + cols * rows <= MAX_SPRITES {
                let sp_idx = sp_pal.alloc(cram);
                if self.try_push_shape_sprites(x0, y0, w, h, shape, sp_idx) {
                    return;
                }
            }
        }
        // Large backgrounds/bars/walls or overflow sprites stamp into the BG Name Table buffer.
        let bg_idx = bg_pal.alloc(cram);
        self.fill_bg_shape([x0, y0, x0 + w, y0 + h], shape, bg_idx, clip);
    }

    fn try_push_shape_sprites(
        &mut self,
        x0: i32,
        y0: i32,
        w: i32,
        h: i32,
        shape: FillShape,
        sp_idx: u8,
    ) -> bool {
        let cols = ((w + 7) / 8) as usize;
        let rows = ((h + 7) / 8) as usize;
        let mut tiles = [[0u8; 2]; 2];
        for (ry, tile_row) in tiles.iter_mut().enumerate().take(rows) {
            for (rx, tile_slot) in tile_row.iter_mut().enumerate().take(cols) {
                let mut cell = [[0u8; 8]; 8];
                for (py, cell_row) in cell.iter_mut().enumerate() {
                    let ly = (ry * 8 + py) as i32;
                    for (px, dst) in cell_row.iter_mut().enumerate() {
                        let lx = (rx * 8 + px) as i32;
                        if lx < w && ly < h && inside_shape(lx, ly, w, h, shape) {
                            *dst = sp_idx;
                        }
                    }
                }
                let Some(tile_idx) = self.frame.intern_tile(encode_tile(&cell)) else {
                    return false;
                };
                *tile_slot = tile_idx;
            }
        }
        for (ry, tile_row) in tiles.iter().enumerate().take(rows) {
            for (rx, &tile_idx) in tile_row.iter().enumerate().take(cols) {
                let sx = x0 + (rx as i32) * 8;
                let sy = y0 + (ry as i32) * 8;
                if sx < SCREEN_WIDTH as i32 && sy < SCREEN_HEIGHT as i32 {
                    self.frame.push_sprite(sx as u8, sy as u8, tile_idx);
                }
            }
        }
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_sprite_item(
        &mut self,
        box_px: [i32; 4],
        sprite: SpriteId,
        frame_no: u16,
        flip_x: bool,
        flip_y: bool,
        tint: Rgba,
        clip: Option<[i32; 4]>,
        bg_pal: &mut PaletteAlloc,
        sp_pal: &mut PaletteAlloc,
    ) {
        let [x0, y0, x1, y1] = box_px;
        let (w, h) = ((x1 - x0).max(1), (y1 - y0).max(1));
        if let Some(rect) = sprite.rect(frame_no)
            && let Some(page_bytes) = sprite.atlas().pages.get(usize::from(rect.page))
            && let Some(bit_page) = BitPage::read(page_bytes)
        {
            let cram_white = rgb_to_cram(tint.r, tint.g, tint.b);
            let cram_black = rgb_to_cram(0, 0, 0);
            if clip.is_none()
                && w <= 16
                && h <= 16
                && x0 >= 0
                && y0 >= 0
                && x0 < SCREEN_WIDTH as i32
                && y0 < SCREEN_HEIGHT as i32
            {
                let white_idx = sp_pal.alloc(cram_white);
                let black_idx = sp_pal.alloc(cram_black);
                if self.try_push_bitpage_sprites(
                    x0, y0, w, h, &bit_page, rect, flip_x, flip_y, white_idx, black_idx,
                ) {
                    return;
                }
            }
            let white_bg = bg_pal.alloc(cram_white);
            let black_bg = bg_pal.alloc(cram_black);
            for py in 0..h {
                for px in 0..w {
                    let sx = if flip_x { w - 1 - px } else { px };
                    let sy = if flip_y { h - 1 - py } else { py };
                    let src_x = u32::from(rect.x) + (sx as u32 * u32::from(rect.w)) / (w as u32);
                    let src_y = u32::from(rect.y) + (sy as u32 * u32::from(rect.h)) / (h as u32);
                    let crumb = bit_page_crumb(&bit_page, src_x, src_y);
                    if crumb != 0 {
                        let idx = if crumb == 1 { black_bg } else { white_bg };
                        self.put_bg_pixel(x0 + px, y0 + py, idx, clip);
                    }
                }
            }
            return;
        }
        self.emit_shape(box_px, FillShape::Rect, tint, clip, bg_pal, sp_pal);
    }

    #[allow(clippy::too_many_arguments)]
    fn try_push_bitpage_sprites(
        &mut self,
        x0: i32,
        y0: i32,
        w: i32,
        h: i32,
        bit_page: &BitPage<'_>,
        rect: game::AtlasRect,
        flip_x: bool,
        flip_y: bool,
        white_idx: u8,
        black_idx: u8,
    ) -> bool {
        let cols = ((w + 7) / 8) as usize;
        let rows = ((h + 7) / 8) as usize;
        if usize::from(self.frame.sprite_count) + cols * rows > MAX_SPRITES {
            return false;
        }
        let mut tiles = [[0u8; 2]; 2];
        for (ry, tile_row) in tiles.iter_mut().enumerate().take(rows) {
            for (rx, tile_slot) in tile_row.iter_mut().enumerate().take(cols) {
                let mut cell = [[0u8; 8]; 8];
                for (py, cell_row) in cell.iter_mut().enumerate() {
                    let ly = (ry * 8 + py) as i32;
                    for (px, dst) in cell_row.iter_mut().enumerate() {
                        let lx = (rx * 8 + px) as i32;
                        if lx < w && ly < h {
                            let sx = if flip_x { w - 1 - lx } else { lx };
                            let sy = if flip_y { h - 1 - ly } else { ly };
                            let src_x =
                                u32::from(rect.x) + (sx as u32 * u32::from(rect.w)) / (w as u32);
                            let src_y =
                                u32::from(rect.y) + (sy as u32 * u32::from(rect.h)) / (h as u32);
                            let crumb = bit_page_crumb(bit_page, src_x, src_y);
                            if crumb != 0 {
                                *dst = if crumb == 1 { black_idx } else { white_idx };
                            }
                        }
                    }
                }
                let Some(tile_idx) = self.frame.intern_tile(encode_tile(&cell)) else {
                    return false;
                };
                *tile_slot = tile_idx;
            }
        }
        for (ry, tile_row) in tiles.iter().enumerate().take(rows) {
            for (rx, &tile_idx) in tile_row.iter().enumerate().take(cols) {
                let sx = x0 + (rx as i32) * 8;
                let sy = y0 + (ry as i32) * 8;
                if sx < SCREEN_WIDTH as i32 && sy < SCREEN_HEIGHT as i32 {
                    self.frame.push_sprite(sx as u8, sy as u8, tile_idx);
                }
            }
        }
        true
    }

    fn fill_bg_shape(
        &mut self,
        box_px: [i32; 4],
        shape: FillShape,
        pal_idx: u8,
        clip: Option<[i32; 4]>,
    ) {
        let [x0, y0, x1, y1] = box_px;
        let (w, h) = ((x1 - x0).max(1), (y1 - y0).max(1));
        let mut start_y = y0.max(0);
        let mut end_y = y1.min(SCREEN_HEIGHT as i32);
        let mut start_x = x0.max(0);
        let mut end_x = x1.min(SCREEN_WIDTH as i32);
        if let Some([cx0, cy0, cx1, cy1]) = clip {
            start_x = start_x.max(cx0);
            start_y = start_y.max(cy0);
            end_x = end_x.min(cx1);
            end_y = end_y.min(cy1);
        }
        if start_x >= end_x || start_y >= end_y {
            return;
        }
        if shape == FillShape::Rect {
            let sx = start_x as usize;
            let ex = end_x as usize;
            for py in (start_y as usize)..(end_y as usize) {
                let row_off = py * SCREEN_WIDTH;
                self.bg_pixels[row_off + sx..row_off + ex].fill(pal_idx);
            }
            return;
        }
        for py in start_y..end_y {
            for px in start_x..end_x {
                if inside_shape(px - x0, py - y0, w, h, shape) {
                    self.bg_pixels[py as usize * SCREEN_WIDTH + px as usize] = pal_idx;
                }
            }
        }
    }

    fn stamp_aligned_text(
        &mut self,
        text: &str,
        x: i32,
        y: i32,
        align: Align,
        pal_idx: u8,
        clip: Option<[i32; 4]>,
    ) {
        for (line_idx, line) in text.split('\n').enumerate() {
            let chars_count = line.chars().count() as i32;
            let width = chars_count * 8;
            let line_x = match align {
                Align::Left => x,
                Align::Center => x - width / 2,
                Align::Right => x - width,
            };
            let line_y = y + (line_idx as i32) * 8;
            self.stamp_text(line, line_x, line_y, pal_idx, clip);
        }
    }

    fn stamp_text(&mut self, line: &str, x: i32, y: i32, pal_idx: u8, clip: Option<[i32; 4]>) {
        for (ci, ch) in line.chars().enumerate() {
            let gx = x + (ci as i32) * 8;
            let rows = glyph_8x8(ch);
            for (ry, &bits) in rows.iter().enumerate() {
                if bits == 0 {
                    continue;
                }
                for rx in 0..8 {
                    if (bits >> (7 - rx)) & 1 != 0 {
                        self.put_bg_pixel(gx + rx, y + ry as i32, pal_idx, clip);
                    }
                }
            }
        }
    }

    fn put_bg_pixel(&mut self, x: i32, y: i32, pal_idx: u8, clip: Option<[i32; 4]>) {
        if x < 0 || y < 0 || x >= SCREEN_WIDTH as i32 || y >= SCREEN_HEIGHT as i32 {
            return;
        }
        if let Some([cx0, cy0, cx1, cy1]) = clip
            && (x < cx0 || y < cy0 || x >= cx1 || y >= cy1)
        {
            return;
        }
        self.bg_pixels[y as usize * SCREEN_WIDTH + x as usize] = pal_idx;
    }
}

fn bit_page_crumb(page: &BitPage<'_>, x: u32, y: u32) -> u8 {
    let [w, h] = page.size();
    if x >= w || y >= h {
        return 0;
    }
    let row = page.row(y);
    let xu = x as usize;
    let base = (xu / 32) * 8 + (xu % 32) / 8;
    let shift = 7 - (xu % 8);
    let Some(&show_byte) = row.get(base) else {
        return 0;
    };
    let Some(&white_byte) = row.get(base + 4) else {
        return 0;
    };
    if (show_byte >> shift) & 1 == 0 {
        0
    } else if (white_byte >> shift) & 1 != 0 {
        2
    } else {
        1
    }
}

fn inside_shape(lx: i32, ly: i32, w: i32, h: i32, shape: FillShape) -> bool {
    match shape {
        FillShape::Rect => true,
        FillShape::Ellipse => {
            if w <= 128 && h <= 128 {
                let dx = (2 * lx + 1 - w) * h;
                let dy = (2 * ly + 1 - h) * w;
                let r = w * h;
                return dx * dx + dy * dy <= r * r;
            }
            // Integer ellipse equation: ((2*lx + 1 - w) * h)^2 + ((2*ly + 1 - h) * w)^2 <= (w * h)^2
            let dx = i64::from(2 * lx + 1 - w) * i64::from(h);
            let dy = i64::from(2 * ly + 1 - h) * i64::from(w);
            let r = i64::from(w) * i64::from(h);
            dx * dx + dy * dy <= r * r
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

fn format_u32(mut n: u32) -> String {
    if n == 0 {
        return String::from("0");
    }
    let mut buf = [0u8; 10];
    let mut at = 10usize;
    while n > 0 {
        at -= 1;
        buf[at] = b'0' + (n % 10) as u8;
        n /= 10;
    }
    let mut out = String::with_capacity(10 - at);
    for &b in &buf[at..] {
        out.push(b as char);
    }
    out
}
