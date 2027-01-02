//! Projects a Linterna [`DrawList`] onto authentic Intellivision STIC hardware structures:
//! `20 x 12` BACKTAB (zero-GRAM GROM ASCII text + deduplicated 64-card GRAM tiles + 4-color Color Stack)
//! and 8 hardware Movable Objects (MOBs).

use crate::grom::{ascii_to_grom, best_grom_match};
use crate::palette::{quantize_color, quantize_rgba};
use crate::render::PIXEL_COUNT;
use crate::stic::{
    BACKTAB_CARDS, BACKTAB_COLS, BACKTAB_ROWS, GRAM_CARDS, MOB_COUNT, Mob, SCREEN_HEIGHT,
    SCREEN_WIDTH, SticFrame, SticMode, encode_color_stack_card,
};
use alloc::string::String;
use alloc::vec::Vec;
use fixed::{Angle, Fx, WorldPos};
use game::one_bit::BitPage;
use game::text::Align;
use game::{ClipRect, Color, DrawItem, DrawList, FillShape, SourceRect, Space, SpriteId, View};

#[derive(Clone, Copy)]
struct TextCell {
    grom_card: u8,
    fg: u8,
}

#[derive(Clone, Copy)]
struct MobCandidate {
    x: i16,
    y: i16,
    double_w: bool,
    y_mag: u8,
    flip_x: bool,
    flip_y: bool,
    behind_bg: bool,
    color: u8,
    pattern: [u8; 8],
}

const EMPTY_PIXEL: u8 = 0;

#[derive(Clone, Debug)]
struct CanvasBuffer {
    pixels: Vec<u8>,
    dirty_cards: [u64; 4],
}

impl CanvasBuffer {
    const fn new() -> Self {
        CanvasBuffer {
            pixels: Vec::new(),
            dirty_cards: [0; 4],
        }
    }

    #[inline]
    fn is_card_dirty(&self, card_idx: usize) -> bool {
        (self.dirty_cards[card_idx >> 6] & (1u64 << (card_idx & 63))) != 0
    }

    #[inline]
    fn clear_card(&mut self, row: usize, col: usize) {
        if self.pixels.is_empty() {
            return;
        }
        let base_x = col * 8;
        for py in 0..8 {
            let row_off = (row * 8 + py) * SCREEN_WIDTH + base_x;
            self.pixels[row_off..row_off + 8].fill(EMPTY_PIXEL);
        }
    }
}

/// Stateful STIC frame projector caching GRAM cards across frames so `gram_dirty` tracks changed tiles accurately.
#[derive(Clone, Debug)]
pub struct Projector {
    cached_gram: [[u8; 8]; GRAM_CARDS],
    canvas: CanvasBuffer,
    initialized: bool,
}

impl Default for Projector {
    fn default() -> Self {
        Self::new()
    }
}

impl Projector {
    pub const fn new() -> Self {
        Projector {
            cached_gram: [[0; 8]; GRAM_CARDS],
            canvas: CanvasBuffer::new(),
            initialized: false,
        }
    }

    /// Projects `list` (drawn for logical virtual screen `screen_size` and camera `view`) into an authentic [`SticFrame`].
    pub fn project(
        &mut self,
        list: &DrawList,
        screen_size: [u16; 2],
        view: View,
        background: Option<Color>,
    ) -> SticFrame {
        let base_bg = background.and_then(quantize_color).unwrap_or(0) & 0x0F;
        let mut frame = SticFrame::new(SticMode::ColorStack);
        frame.border = base_bg;
        frame.color_stack = [base_bg; 4];

        let mut text_grid = [None::<TextCell>; BACKTAB_CARDS];
        let mut mob_candidates: Vec<MobCandidate> = Vec::new();
        let mut gram_list: Vec<[u8; 8]> = Vec::new();

        let sw = (screen_size[0].max(1)) as i64;
        let sh = (screen_size[1].max(1)) as i64;
        let xform = Mapper { sw, sh, view };

        // Sort items stably by (Space, layer, list_index): World items draw before Screen items.
        let items = list.items();
        let mut order: Vec<(Space, i8, usize)> = Vec::with_capacity(items.len());
        for (idx, (_, _, item)) in items.iter().enumerate() {
            order.push((list.space(idx), item_layer(item), idx));
        }
        order.sort_by_key(|&(space, layer, idx)| (space, layer, idx));

        for (space, layer, idx) in order {
            let clip = list.clip(idx).map(|c| xform.map_clip(c));
            let flash = list.flash(idx).and_then(quantize_rgba);
            let item = &items[idx].2;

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
                    if let Some(fg) = flash.or_else(|| quantize_color(*color)) {
                        let [px, py] = xform.map_pos(*pos, space);
                        let max_cols =
                            max_width.map(|mw| (xform.map_extent_x(mw, space).max(8) / 8) as usize);
                        place_grom_text(&mut text_grid, text, px, py, *align, max_cols, fg, clip);
                    }
                }
                DrawItem::Number {
                    pos, value, color, ..
                } => {
                    if let Some(fg) = flash.or_else(|| quantize_color(*color)) {
                        let [px, py] = xform.map_pos(*pos, space);
                        let digits = format_u32(*value);
                        let s = core::str::from_utf8(&digits.0[..digits.1]).unwrap_or("0");
                        place_grom_text(
                            &mut text_grid,
                            s,
                            px,
                            py - 4,
                            Align::Center,
                            None,
                            fg,
                            clip,
                        );
                    }
                }
                DrawItem::Circle {
                    center,
                    radius,
                    color,
                } => {
                    let Some(c) = flash.or_else(|| quantize_color(*color)) else {
                        continue;
                    };
                    let [cx, cy] = xform.map_pos(*center, space);
                    let rx = xform.map_extent_x(*radius, space).max(1);
                    let ry = xform.map_extent_y(*radius, space).max(1);
                    let w = rx * 2;
                    let h = ry * 2;
                    if mob_candidates.len() < MOB_COUNT && w <= 16 && h <= 16 && clip.is_none() {
                        mob_candidates.push(circle_mob(cx, cy, rx, ry, c, layer < 0));
                    } else {
                        draw_ellipse(&mut self.canvas, cx, cy, rx, ry, c, clip);
                    }
                }
                DrawItem::Fill {
                    center,
                    half,
                    shape,
                    color,
                    ..
                } => {
                    let Some(c) = flash.or_else(|| quantize_rgba(*color)) else {
                        continue;
                    };
                    let [cx, cy] = xform.map_pos(*center, space);
                    let hx = xform.map_extent_x(half.x, space);
                    let hy = xform.map_extent_y(half.y, space);
                    if hx <= 0 && hy <= 0 {
                        continue;
                    }
                    let w = (hx * 2).max(1);
                    let h = (hy * 2).max(1);
                    match shape {
                        FillShape::Ellipse => {
                            if mob_candidates.len() < MOB_COUNT
                                && layer >= 0
                                && w <= 16
                                && h <= 16
                                && clip.is_none()
                            {
                                mob_candidates.push(circle_mob(
                                    cx,
                                    cy,
                                    hx.max(1),
                                    hy.max(1),
                                    c,
                                    false,
                                ));
                            } else {
                                draw_ellipse(
                                    &mut self.canvas,
                                    cx,
                                    cy,
                                    hx.max(1),
                                    hy.max(1),
                                    c,
                                    clip,
                                );
                            }
                        }
                        FillShape::Rect => {
                            if mob_candidates.len() < MOB_COUNT
                                && layer > 0
                                && w <= 16
                                && h <= 16
                                && clip.is_none()
                            {
                                mob_candidates.push(rect_mob(cx - hx, cy - hy, w, h, c, false));
                            } else {
                                draw_rect(&mut self.canvas, cx - hx, cy - hy, w, h, c, clip);
                            }
                        }
                    }
                }
                DrawItem::Rect {
                    center,
                    half,
                    color,
                } => {
                    let Some(c) = flash.or_else(|| quantize_color(*color)) else {
                        continue;
                    };
                    let [cx, cy] = xform.map_pos(*center, space);
                    let hx = xform.map_extent_x(half.x, space);
                    let hy = xform.map_extent_y(half.y, space);
                    let w = (hx * 2).max(1);
                    let h = (hy * 2).max(1);
                    draw_rect(&mut self.canvas, cx - hx, cy - hy, w, h, c, clip);
                }
                DrawItem::RectEx {
                    center,
                    half,
                    angle,
                    scale,
                    color,
                } => {
                    let Some(c) = flash.or_else(|| quantize_color(*color)) else {
                        continue;
                    };
                    let [cx, cy] = xform.map_pos(*center, space);
                    let hx = xform.map_extent_x(half.x * scale.x.abs(), space).max(1);
                    let hy = xform.map_extent_y(half.y * scale.y.abs(), space).max(1);
                    draw_rotated_rect(&mut self.canvas, cx, cy, hx, hy, *angle, c, clip);
                }
                DrawItem::Sprite {
                    center,
                    half,
                    sprite,
                    frame: sprite_frame,
                    flip_x,
                    tint,
                    ..
                } => {
                    let color = flash.or_else(|| sprite_tint_color(*tint));
                    let Some(c) = color else {
                        continue;
                    };
                    let [cx, cy] = xform.map_pos(*center, space);
                    let hx = xform.map_extent_x(half.x, space).max(1);
                    let hy = xform.map_extent_y(half.y, space).max(1);
                    let w = (hx * 2).max(1);
                    let h = (hy * 2).max(1);
                    let pat = sample_sprite_8x8(*sprite, *sprite_frame, None);
                    if mob_candidates.len() < MOB_COUNT && w <= 16 && h <= 16 && clip.is_none() {
                        mob_candidates.push(MobCandidate {
                            x: (cx - hx) as i16,
                            y: (cy - hy) as i16,
                            double_w: w > 8,
                            y_mag: if h > 8 { 2 } else { 1 },
                            flip_x: *flip_x,
                            flip_y: false,
                            behind_bg: layer < 0,
                            color: c,
                            pattern: pat,
                        });
                    } else {
                        blit_pattern(
                            &mut self.canvas,
                            cx - hx,
                            cy - hy,
                            w,
                            h,
                            &pat,
                            *flip_x,
                            false,
                            c,
                            clip,
                        );
                    }
                }
                DrawItem::SpriteRect {
                    center,
                    half,
                    sprite,
                    frame: sprite_frame,
                    source,
                    flip_x,
                    tint,
                    ..
                } => {
                    if source.w == 0 || source.h == 0 {
                        continue;
                    }
                    let Some(c) = flash.or_else(|| sprite_tint_color(*tint)) else {
                        continue;
                    };
                    let [cx, cy] = xform.map_pos(*center, space);
                    let hx = xform.map_extent_x(half.x, space).max(1);
                    let hy = xform.map_extent_y(half.y, space).max(1);
                    let w = (hx * 2).max(1);
                    let h = (hy * 2).max(1);
                    let pat = sample_sprite_8x8(*sprite, *sprite_frame, Some(*source));
                    if mob_candidates.len() < MOB_COUNT && w <= 16 && h <= 16 && clip.is_none() {
                        mob_candidates.push(MobCandidate {
                            x: (cx - hx) as i16,
                            y: (cy - hy) as i16,
                            double_w: w > 8,
                            y_mag: if h > 8 { 2 } else { 1 },
                            flip_x: *flip_x,
                            flip_y: false,
                            behind_bg: layer < 0,
                            color: c,
                            pattern: pat,
                        });
                    } else {
                        blit_pattern(
                            &mut self.canvas,
                            cx - hx,
                            cy - hy,
                            w,
                            h,
                            &pat,
                            *flip_x,
                            false,
                            c,
                            clip,
                        );
                    }
                }
                DrawItem::SpriteEx {
                    center,
                    half,
                    scale,
                    sprite,
                    frame: sprite_frame,
                    flip_x,
                    flip_y,
                    tint,
                    ..
                } => {
                    let Some(c) = flash.or_else(|| sprite_tint_color(*tint)) else {
                        continue;
                    };
                    let [cx, cy] = xform.map_pos(*center, space);
                    let hx = xform.map_extent_x(half.x * scale.x.abs(), space).max(1);
                    let hy = xform.map_extent_y(half.y * scale.y.abs(), space).max(1);
                    let w = (hx * 2).max(1);
                    let h = (hy * 2).max(1);
                    let pat = sample_sprite_8x8(*sprite, *sprite_frame, None);
                    if mob_candidates.len() < MOB_COUNT && w <= 16 && h <= 16 && clip.is_none() {
                        mob_candidates.push(MobCandidate {
                            x: (cx - hx) as i16,
                            y: (cy - hy) as i16,
                            double_w: w > 8,
                            y_mag: if h > 8 { 2 } else { 1 },
                            flip_x: *flip_x,
                            flip_y: *flip_y,
                            behind_bg: layer < 0,
                            color: c,
                            pattern: pat,
                        });
                    } else {
                        blit_pattern(
                            &mut self.canvas,
                            cx - hx,
                            cy - hy,
                            w,
                            h,
                            &pat,
                            *flip_x,
                            *flip_y,
                            c,
                            clip,
                        );
                    }
                }
                DrawItem::Polyline {
                    origin,
                    rings,
                    color,
                    ..
                } => {
                    let Some(c) = flash.or_else(|| quantize_rgba(*color)) else {
                        continue;
                    };
                    for ring in rings {
                        if ring.points.len() < 2 {
                            continue;
                        }
                        for pair in ring.points.windows(2) {
                            let p0 = xform.map_pos(
                                WorldPos::from_units(
                                    origin.local[0] + pair[0].x,
                                    origin.local[1] + pair[0].y,
                                ),
                                space,
                            );
                            let p1 = xform.map_pos(
                                WorldPos::from_units(
                                    origin.local[0] + pair[1].x,
                                    origin.local[1] + pair[1].y,
                                ),
                                space,
                            );
                            draw_line(&mut self.canvas, p0[0], p0[1], p1[0], p1[1], c, clip);
                        }
                        if ring.closed {
                            let first = ring.points[0];
                            let last = ring.points[ring.points.len() - 1];
                            let p0 = xform.map_pos(
                                WorldPos::from_units(
                                    origin.local[0] + last.x,
                                    origin.local[1] + last.y,
                                ),
                                space,
                            );
                            let p1 = xform.map_pos(
                                WorldPos::from_units(
                                    origin.local[0] + first.x,
                                    origin.local[1] + first.y,
                                ),
                                space,
                            );
                            draw_line(&mut self.canvas, p0[0], p0[1], p1[0], p1[1], c, clip);
                        }
                    }
                }
                DrawItem::Polygon {
                    origin,
                    points,
                    indices,
                    color,
                    ..
                } => {
                    let Some(c) = flash.or_else(|| quantize_rgba(*color)) else {
                        continue;
                    };
                    for tri in indices.chunks_exact(3) {
                        let (Some(&p0), Some(&p1), Some(&p2)) = (
                            points.get(tri[0] as usize),
                            points.get(tri[1] as usize),
                            points.get(tri[2] as usize),
                        ) else {
                            continue;
                        };
                        let a = xform.map_pos(
                            WorldPos::from_units(origin.local[0] + p0.x, origin.local[1] + p0.y),
                            space,
                        );
                        let b = xform.map_pos(
                            WorldPos::from_units(origin.local[0] + p1.x, origin.local[1] + p1.y),
                            space,
                        );
                        let d = xform.map_pos(
                            WorldPos::from_units(origin.local[0] + p2.x, origin.local[1] + p2.y),
                            space,
                        );
                        draw_triangle(&mut self.canvas, a, b, d, c, clip);
                    }
                }
                // Lighting/video/3D/target items have no hardware counterpart on STIC and are skipped safely.
                DrawItem::Light { .. }
                | DrawItem::LightEx { .. }
                | DrawItem::Occluder { .. }
                | DrawItem::Target { .. }
                | DrawItem::Video { .. }
                | DrawItem::Mesh { .. } => {}
            }
        }

        // 1. Allocate GRAM cards for up to 8 hardware MOBs first so moving actors stay pixel-sharp.
        for (slot, cand) in mob_candidates.iter().take(MOB_COUNT).enumerate() {
            let (gram, card) = alloc_card(&mut gram_list, &cand.pattern);
            frame.mobs[slot] = Mob {
                visible: true,
                interact: true,
                double_width: cand.double_w,
                screen_x: cand.x,
                screen_y: cand.y,
                double_y_res: false,
                y_mag: cand.y_mag,
                flip_x: cand.flip_x,
                flip_y: cand.flip_y,
                behind_background: cand.behind_bg,
                gram,
                card,
                color: cand.color,
            };
        }

        // 2. Choose up to 4 Color Stack background colors from row/cell background fills.
        let mut cell_bg = [base_bg; BACKTAB_CARDS];
        let mut stack_colors: Vec<u8> = Vec::with_capacity(4);
        stack_colors.push(base_bg);

        for row in 0..BACKTAB_ROWS {
            for col in 0..BACKTAB_COLS {
                let idx = row * BACKTAB_COLS + col;
                if !self.canvas.is_card_dirty(idx) {
                    continue;
                }
                let mut counts = [0u8; 16];
                let mut filled = 0u8;
                for py in 0..8 {
                    let y = row * 8 + py;
                    for px in 0..8 {
                        let x = col * 8 + px;
                        let raw = self.canvas.pixels[y * SCREEN_WIDTH + x];
                        if raw != EMPTY_PIXEL {
                            counts[((raw - 1) & 0x0F) as usize] += 1;
                            filled += 1;
                        }
                    }
                }
                // If an entire 8x8 cell is solidly painted (or has text over a solid banner), capture its BG color.
                if filled == 64 {
                    let mut top_c = base_bg;
                    let mut top_n = 0u8;
                    for (ci, &cnt) in counts.iter().enumerate() {
                        if cnt > top_n {
                            top_n = cnt;
                            top_c = ci as u8;
                        }
                    }
                    if top_n == 64 && (text_grid[idx].is_some() || stack_colors.contains(&top_c)) {
                        cell_bg[idx] = top_c;
                        if !stack_colors.contains(&top_c) && stack_colors.len() < 4 {
                            stack_colors.push(top_c);
                        }
                    }
                }
            }
        }
        for (i, &c) in stack_colors.iter().enumerate() {
            frame.color_stack[i] = c;
        }

        // 3. Encode all 240 BACKTAB cells (GROM text first, otherwise deduplicated GRAM / GROM tiles).
        let mut cs_idx: usize = 0;
        for row in 0..BACKTAB_ROWS {
            for col in 0..BACKTAB_COLS {
                let cell_idx = row * BACKTAB_COLS + col;
                let want_bg = cell_bg[cell_idx];
                let next_cs = (cs_idx + 1) & 3;
                let advance =
                    frame.color_stack[cs_idx] != want_bg && frame.color_stack[next_cs] == want_bg;
                if advance {
                    cs_idx = next_cs;
                }
                let active_bg = frame.color_stack[cs_idx];

                let card_dirty = self.canvas.is_card_dirty(cell_idx);
                if let Some(t) = text_grid[cell_idx] {
                    frame.backtab[cell_idx] =
                        encode_color_stack_card(t.grom_card, false, t.fg, advance);
                    if card_dirty {
                        self.canvas.clear_card(row, col);
                    }
                    continue;
                }
                if !card_dirty {
                    if active_bg == base_bg {
                        frame.backtab[cell_idx] = encode_color_stack_card(0, false, 0, advance);
                    } else {
                        frame.backtab[cell_idx] =
                            encode_color_stack_card(95, false, base_bg, advance);
                    }
                    continue;
                }

                // Determine dominant non-background foreground color in this dirty 8x8 cell.
                let mut counts = [0u8; 16];
                for py in 0..8 {
                    let y = row * 8 + py;
                    for px in 0..8 {
                        let x = col * 8 + px;
                        let raw = self.canvas.pixels[y * SCREEN_WIDTH + x];
                        let c = if raw == EMPTY_PIXEL {
                            base_bg
                        } else {
                            (raw - 1) & 0x0F
                        };
                        if c != active_bg {
                            counts[c as usize] += 1;
                        }
                    }
                }
                let mut fg = active_bg;
                let mut best = 0u8;
                for (ci, &cnt) in counts.iter().enumerate() {
                    if cnt > best {
                        best = cnt;
                        fg = ci as u8;
                    }
                }
                if best == 0 {
                    // Empty background cell -> GROM card 0 (' ')
                    frame.backtab[cell_idx] = encode_color_stack_card(0, false, 0, advance);
                    self.canvas.clear_card(row, col);
                    continue;
                }

                let mut pattern = [0u8; 8];
                for (py, dst_row) in pattern.iter_mut().enumerate() {
                    let y = row * 8 + py;
                    let mut row_bits = 0u8;
                    for px in 0..8 {
                        let x = col * 8 + px;
                        let raw = self.canvas.pixels[y * SCREEN_WIDTH + x];
                        let c = if raw == EMPTY_PIXEL {
                            base_bg
                        } else {
                            (raw - 1) & 0x0F
                        };
                        if c != active_bg {
                            row_bits |= 0x80u8 >> px;
                        }
                    }
                    *dst_row = row_bits;
                }
                self.canvas.clear_card(row, col);

                let (gram, card) = alloc_card(&mut gram_list, &pattern);
                frame.backtab[cell_idx] = encode_color_stack_card(card, gram, fg, advance);
            }
        }
        self.canvas.dirty_cards = [0; 4];

        // 4. Write deduplicated GRAM cards and compute `gram_dirty` bitmask against cached GRAM.
        frame.gram_used = (gram_list.len().min(GRAM_CARDS)) as u8;
        let mut dirty = 0u64;
        for (i, card_bits) in gram_list.iter().take(GRAM_CARDS).enumerate() {
            frame.gram[i] = *card_bits;
            if !self.initialized || self.cached_gram[i] != *card_bits {
                dirty |= 1u64 << i;
                self.cached_gram[i] = *card_bits;
            }
        }
        self.initialized = true;
        frame.gram_dirty = dirty;
        frame
    }
}

struct Mapper {
    sw: i64,
    sh: i64,
    view: View,
}

impl Mapper {
    fn map_pos(&self, pos: WorldPos, space: Space) -> [i32; 2] {
        match space {
            Space::Screen => {
                // pos.local[i] is Q16.16 fixed-point virtual pixels.
                let vx = i64::from(pos.local[0].raw());
                let vy = i64::from(pos.local[1].raw());
                let sx = ((vx * (SCREEN_WIDTH as i64)) + (self.sw << 15)) / (self.sw << 16);
                let sy = ((vy * (SCREEN_HEIGHT as i64)) + (self.sh << 15)) / (self.sh << 16);
                [sx as i32, sy as i32]
            }
            Space::World => {
                let delta = pos - self.view.center;
                let hh = i64::from(self.view.half_height.raw().max(1));
                let hw = (hh * (SCREEN_WIDTH as i64)) / (SCREEN_HEIGHT as i64);
                let dx = i64::from(delta.x.raw());
                let dy = i64::from(delta.y.raw());
                let sx = (SCREEN_WIDTH as i64) / 2 + (dx * ((SCREEN_WIDTH as i64) / 2)) / hw.max(1);
                let sy = (SCREEN_HEIGHT as i64) / 2 - (dy * ((SCREEN_HEIGHT as i64) / 2)) / hh;
                [sx as i32, sy as i32]
            }
        }
    }

    fn map_extent_x(&self, v: Fx, space: Space) -> i32 {
        let raw = i64::from(v.raw().abs());
        match space {
            Space::Screen => {
                ((raw * (SCREEN_WIDTH as i64) + (self.sw << 15)) / (self.sw << 16)) as i32
            }
            Space::World => {
                let hh = i64::from(self.view.half_height.raw().max(1));
                let hw = ((hh * (SCREEN_WIDTH as i64)) / (SCREEN_HEIGHT as i64)).max(1);
                ((raw * ((SCREEN_WIDTH as i64) / 2) + hw / 2) / hw) as i32
            }
        }
    }

    fn map_extent_y(&self, v: Fx, space: Space) -> i32 {
        let raw = i64::from(v.raw().abs());
        match space {
            Space::Screen => {
                ((raw * (SCREEN_HEIGHT as i64) + (self.sh << 15)) / (self.sh << 16)) as i32
            }
            Space::World => {
                let hh = i64::from(self.view.half_height.raw().max(1));
                ((raw * ((SCREEN_HEIGHT as i64) / 2) + hh / 2) / hh) as i32
            }
        }
    }

    fn map_clip(&self, c: ClipRect) -> [i32; 4] {
        let x0 = ((i64::from(c.x) * (SCREEN_WIDTH as i64)) / self.sw) as i32;
        let y0 = ((i64::from(c.y) * (SCREEN_HEIGHT as i64)) / self.sh) as i32;
        let x1 = (((i64::from(c.x) + i64::from(c.w)) * (SCREEN_WIDTH as i64)) / self.sw) as i32;
        let y1 = (((i64::from(c.y) + i64::from(c.h)) * (SCREEN_HEIGHT as i64)) / self.sh) as i32;
        [x0, y0, x1, y1]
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
        DrawItem::Rect { .. }
        | DrawItem::Circle { .. }
        | DrawItem::RectEx { .. }
        | DrawItem::Number { .. }
        | DrawItem::Light { .. }
        | DrawItem::LightEx { .. }
        | DrawItem::Occluder { .. } => 0,
    }
}

fn sprite_tint_color(tint: Color) -> Option<u8> {
    quantize_color(tint)
}

fn alloc_card(gram_list: &mut Vec<[u8; 8]>, pattern: &[u8; 8]) -> (bool, u8) {
    if *pattern == [0u8; 8] {
        return (false, 0);
    }
    if *pattern == [0xFFu8; 8] {
        return (false, 95); // GROM card 95 is solid 8x8 block!
    }
    if let Some(existing) = gram_list.iter().position(|p| p == pattern) {
        return (true, existing as u8);
    }
    if gram_list.len() < GRAM_CARDS {
        let idx = gram_list.len() as u8;
        gram_list.push(*pattern);
        return (true, idx);
    }
    let (grom_idx, _) = best_grom_match(pattern);
    (false, grom_idx)
}

fn circle_mob(cx: i32, cy: i32, rx: i32, ry: i32, color: u8, behind_bg: bool) -> MobCandidate {
    let double_w = rx * 2 > 8;
    let double_h = ry * 2 > 8;
    let pw = if double_w { 16 } else { 8 };
    let ph = if double_h { 16 } else { 8 };
    let mut pat = [0u8; 8];
    let rx2 = (rx.max(1) * rx.max(1)) as i64;
    let ry2 = (ry.max(1) * ry.max(1)) as i64;
    let limit = rx2 * ry2;
    for row in 0..8i32 {
        let dy = ((row * ph) / 8 + ph / 16) - (ph / 2);
        let mut bits = 0u8;
        for col in 0..8i32 {
            let dx = ((col * pw) / 8 + pw / 16) - (pw / 2);
            let d = (i64::from(dx * dx) * ry2) + (i64::from(dy * dy) * rx2);
            if d <= limit {
                bits |= 0x80u8 >> col;
            }
        }
        pat[row as usize] = bits;
    }
    MobCandidate {
        x: (cx - pw / 2) as i16,
        y: (cy - ph / 2) as i16,
        double_w,
        y_mag: if double_h { 2 } else { 1 },
        flip_x: false,
        flip_y: false,
        behind_bg,
        color,
        pattern: pat,
    }
}

fn rect_mob(x: i32, y: i32, w: i32, h: i32, color: u8, behind_bg: bool) -> MobCandidate {
    let double_w = w > 8;
    let double_h = h > 8;
    let cols = if double_w {
        ((w + 1) / 2).clamp(1, 8)
    } else {
        w.clamp(1, 8)
    };
    let rows = if double_h {
        ((h + 1) / 2).clamp(1, 8)
    } else {
        h.clamp(1, 8)
    };
    let row_mask = 0xFFu8 << (8 - cols);
    let mut pat = [0u8; 8];
    for row_slot in pat.iter_mut().take(rows as usize) {
        *row_slot = row_mask;
    }
    MobCandidate {
        x: x as i16,
        y: y as i16,
        double_w,
        y_mag: if double_h { 2 } else { 1 },
        flip_x: false,
        flip_y: false,
        behind_bg,
        color,
        pattern: pat,
    }
}

fn sample_sprite_8x8(sprite: SpriteId, frame: u16, sub: Option<SourceRect>) -> [u8; 8] {
    let Some(rect) = sprite.rect(frame) else {
        return [0x3C, 0x7E, 0xFF, 0xDB, 0xFF, 0x7E, 0x3C, 0x18];
    };
    let atlas = sprite.atlas();
    let src = sub.unwrap_or(SourceRect::new(0, 0, rect.w, rect.h));
    let sx0 = i32::from(rect.x) + i32::from(src.x);
    let sy0 = i32::from(rect.y) + i32::from(src.y);
    let sw = i32::from(src.w.max(1));
    let sh = i32::from(src.h.max(1));

    if let Some(file) = atlas.pages.get(usize::from(rect.page)).copied()
        && BitPage::is(file)
        && let Some(page) = BitPage::read(file)
    {
        let [pw, ph] = page.size();
        let mut pat = [0u8; 8];
        for r in 0..8i32 {
            let py = (sy0 + (r * sh) / 8).clamp(0, (ph.saturating_sub(1)) as i32) as u32;
            let row_bytes = page.row(py);
            let mut bits = 0u8;
            for c in 0..8i32 {
                let px = (sx0 + (c * sw) / 8).clamp(0, (pw.saturating_sub(1)) as i32);
                let pair_base = (px / 32) as usize * 8 + (px % 32 / 8) as usize;
                if let Some(&mask_byte) = row_bytes.get(pair_base)
                    && (mask_byte & (0x80u8 >> (px % 8))) != 0
                {
                    bits |= 0x80u8 >> c;
                }
            }
            pat[r as usize] = bits;
        }
        return pat;
    }

    // Deterministic silhouette badge derived from sprite name when PNG unpacking is omitted on 16-bit target.
    deterministic_sprite_glyph(sprite.name(), frame)
}

fn deterministic_sprite_glyph(name: &str, frame: u16) -> [u8; 8] {
    let mut h: u32 = 0x811C_9DC5 ^ u32::from(frame);
    for &b in name.as_bytes() {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x0100_0193);
    }
    let mut out = [0u8; 8];
    out[0] = 0x18;
    out[7] = 0x24;
    for (r, row_slot) in out.iter_mut().enumerate().take(7).skip(1) {
        let nibble = ((h >> ((r * 4) % 24)) & 0x0F) as u8 | 0x03;
        let left = (nibble & 0x0F) << 4;
        let right = left.reverse_bits();
        *row_slot = left | right;
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn place_grom_text(
    grid: &mut [Option<TextCell>; BACKTAB_CARDS],
    text: &str,
    px: i32,
    py: i32,
    align: Align,
    max_cols: Option<usize>,
    fg: u8,
    clip: Option<[i32; 4]>,
) {
    let base_row = (py + 3).div_euclid(8);
    let wrap = max_cols.unwrap_or(BACKTAB_COLS).max(1);
    let mut lines: Vec<String> = Vec::new();
    for raw_line in text.split('\n') {
        if raw_line.len() <= wrap {
            lines.push(String::from(raw_line));
        } else {
            let mut cur = String::new();
            for word in raw_line.split(' ') {
                if cur.is_empty() {
                    cur.push_str(word);
                } else if cur.len() + 1 + word.len() <= wrap {
                    cur.push(' ');
                    cur.push_str(word);
                } else {
                    lines.push(cur);
                    cur = String::from(word);
                }
            }
            if !cur.is_empty() {
                lines.push(cur);
            }
        }
    }

    for (line_idx, line) in lines.iter().enumerate() {
        let row = base_row + (line_idx as i32);
        if row < 0 || row >= BACKTAB_ROWS as i32 {
            continue;
        }
        let chars: Vec<u8> = line.bytes().collect();
        let len = chars.len() as i32;
        let start_col = match align {
            Align::Left => (px + 3).div_euclid(8),
            Align::Center => (px - len * 4 + 3).div_euclid(8),
            Align::Right => (px - len * 8 + 3).div_euclid(8),
        };
        for (i, &ch) in chars.iter().enumerate() {
            let col = start_col + (i as i32);
            if col < 0 || col >= BACKTAB_COLS as i32 {
                continue;
            }
            if let Some([cx0, cy0, cx1, cy1]) = clip {
                let sx = col * 8 + 4;
                let sy = row * 8 + 4;
                if sx < cx0 || sx >= cx1 || sy < cy0 || sy >= cy1 {
                    continue;
                }
            }
            grid[(row as usize) * BACKTAB_COLS + (col as usize)] = Some(TextCell {
                grom_card: ascii_to_grom(ch),
                fg: fg & 0x0F,
            });
        }
    }
}

fn format_u32(mut v: u32) -> ([u8; 10], usize) {
    if v == 0 {
        let mut buf = [0u8; 10];
        buf[0] = b'0';
        return (buf, 1);
    }
    let mut rev = [0u8; 10];
    let mut n = 0;
    while v > 0 {
        rev[n] = b'0' + (v % 10) as u8;
        v /= 10;
        n += 1;
    }
    let mut out = [0u8; 10];
    for i in 0..n {
        out[i] = rev[n - 1 - i];
    }
    (out, n)
}

#[inline]
fn put_px(canvas: &mut CanvasBuffer, x: i32, y: i32, color: u8, clip: Option<[i32; 4]>) {
    if x < 0 || x >= SCREEN_WIDTH as i32 || y < 0 || y >= SCREEN_HEIGHT as i32 {
        return;
    }
    if let Some([x0, y0, x1, y1]) = clip
        && (x < x0 || x >= x1 || y < y0 || y >= y1)
    {
        return;
    }
    if canvas.pixels.is_empty() {
        canvas.pixels = alloc::vec![EMPTY_PIXEL; PIXEL_COUNT];
    }
    let ux = x as usize;
    let uy = y as usize;
    canvas.pixels[uy * SCREEN_WIDTH + ux] = (color & 0x0F) + 1;
    let card = (uy / 8) * BACKTAB_COLS + (ux / 8);
    canvas.dirty_cards[card >> 6] |= 1u64 << (card & 63);
}

fn draw_rect(
    canvas: &mut CanvasBuffer,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    color: u8,
    clip: Option<[i32; 4]>,
) {
    let mut x0 = x.max(0);
    let mut y0 = y.max(0);
    let mut x1 = (x + w).min(SCREEN_WIDTH as i32);
    let mut y1 = (y + h).min(SCREEN_HEIGHT as i32);
    if let Some([cx0, cy0, cx1, cy1]) = clip {
        x0 = x0.max(cx0);
        y0 = y0.max(cy0);
        x1 = x1.min(cx1);
        y1 = y1.min(cy1);
    }
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    if canvas.pixels.is_empty() {
        canvas.pixels = alloc::vec![EMPTY_PIXEL; PIXEL_COUNT];
    }
    let val = (color & 0x0F) + 1;
    let ux0 = x0 as usize;
    let ux1 = x1 as usize;
    for py in (y0 as usize)..(y1 as usize) {
        let base = py * SCREEN_WIDTH;
        canvas.pixels[base + ux0..base + ux1].fill(val);
    }
    let c0 = ux0 / 8;
    let c1 = (ux1 - 1) / 8;
    let r0 = (y0 as usize) / 8;
    let r1 = ((y1 as usize) - 1) / 8;
    for r in r0..=r1 {
        for c in c0..=c1 {
            let card = r * BACKTAB_COLS + c;
            canvas.dirty_cards[card >> 6] |= 1u64 << (card & 63);
        }
    }
}

fn draw_ellipse(
    canvas: &mut CanvasBuffer,
    cx: i32,
    cy: i32,
    rx: i32,
    ry: i32,
    color: u8,
    clip: Option<[i32; 4]>,
) {
    let rx2 = i64::from(rx * rx);
    let ry2 = i64::from(ry * ry);
    let limit = rx2 * ry2;
    let x0 = (cx - rx).max(0);
    let x1 = (cx + rx).min(SCREEN_WIDTH as i32 - 1);
    let y0 = (cy - ry).max(0);
    let y1 = (cy + ry).min(SCREEN_HEIGHT as i32 - 1);
    for py in y0..=y1 {
        let dy = i64::from(py - cy);
        for px in x0..=x1 {
            let dx = i64::from(px - cx);
            if dx * dx * ry2 + dy * dy * rx2 <= limit {
                put_px(canvas, px, py, color, clip);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_rotated_rect(
    canvas: &mut CanvasBuffer,
    cx: i32,
    cy: i32,
    hx: i32,
    hy: i32,
    angle: Angle,
    color: u8,
    clip: Option<[i32; 4]>,
) {
    let cos = angle.cos().raw();
    let sin = angle.sin().raw();
    let bound = hx + hy + 1;
    let x0 = (cx - bound).max(0);
    let x1 = (cx + bound).min(SCREEN_WIDTH as i32 - 1);
    let y0 = (cy - bound).max(0);
    let y1 = (cy + bound).min(SCREEN_HEIGHT as i32 - 1);
    for py in y0..=y1 {
        let dy = py - cy;
        for px in x0..=x1 {
            let dx = px - cx;
            let lx =
                ((i64::from(dx) * i64::from(cos) + i64::from(dy) * i64::from(sin)) >> 16) as i32;
            let ly =
                ((-i64::from(dx) * i64::from(sin) + i64::from(dy) * i64::from(cos)) >> 16) as i32;
            if lx.abs() <= hx && ly.abs() <= hy {
                put_px(canvas, px, py, color, clip);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn blit_pattern(
    canvas: &mut CanvasBuffer,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    pat: &[u8; 8],
    flip_x: bool,
    flip_y: bool,
    color: u8,
    clip: Option<[i32; 4]>,
) {
    for oy in 0..h {
        let mut sy = ((oy * 8) / h.max(1)).clamp(0, 7);
        if flip_y {
            sy = 7 - sy;
        }
        let bits = pat[sy as usize];
        for ox in 0..w {
            let mut sx = ((ox * 8) / w.max(1)).clamp(0, 7);
            if flip_x {
                sx = 7 - sx;
            }
            if (bits & (0x80u8 >> sx)) != 0 {
                put_px(canvas, x + ox, y + oy, color, clip);
            }
        }
    }
}

fn draw_line(
    canvas: &mut CanvasBuffer,
    mut x0: i32,
    mut y0: i32,
    x1: i32,
    y1: i32,
    color: u8,
    clip: Option<[i32; 4]>,
) {
    let dx = (x1 - x0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let dy = -(y1 - y0).abs();
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    loop {
        put_px(canvas, x0, y0, color, clip);
        if x0 == x1 && y0 == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x0 += sx;
        }
        if e2 <= dx {
            err += dx;
            y0 += sy;
        }
    }
}

fn draw_triangle(
    canvas: &mut CanvasBuffer,
    a: [i32; 2],
    b: [i32; 2],
    c: [i32; 2],
    color: u8,
    clip: Option<[i32; 4]>,
) {
    let min_x = a[0].min(b[0]).min(c[0]).max(0);
    let max_x = a[0].max(b[0]).max(c[0]).min(SCREEN_WIDTH as i32 - 1);
    let min_y = a[1].min(b[1]).min(c[1]).max(0);
    let max_y = a[1].max(b[1]).max(c[1]).min(SCREEN_HEIGHT as i32 - 1);
    let edge = |p: [i32; 2], q: [i32; 2], r: [i32; 2]| -> i64 {
        i64::from(r[0] - p[0]) * i64::from(q[1] - p[1])
            - i64::from(r[1] - p[1]) * i64::from(q[0] - p[0])
    };
    let area = edge(a, b, c);
    if area == 0 {
        return;
    }
    for py in min_y..=max_y {
        for px in min_x..=max_x {
            let p = [px, py];
            let w0 = edge(b, c, p);
            let w1 = edge(c, a, p);
            let w2 = edge(a, b, p);
            let inside = if area > 0 {
                w0 >= 0 && w1 >= 0 && w2 >= 0
            } else {
                w0 <= 0 && w1 <= 0 && w2 <= 0
            };
            if inside {
                put_px(canvas, px, py, color, clip);
            }
        }
    }
}
