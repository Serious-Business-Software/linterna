//! Projects a Linterna [`DrawList`] onto Atari 2600 NTSC TIA hardware registers (`P0`, `P1`, `M0`,
//! `M1`, `BL`, and the 40x48 asymmetric `PF0/PF1/PF2` playfield) using pure integer math.

use crate::palette::{color_to_tia, rgb_to_tia};
use crate::tia::{HEIGHT, PF_COLS, PF_ROWS, PlayerSprite, TiaFrame, WIDTH, pf_bit};
use alloc::vec::Vec;
use fixed::{CHUNK_SHIFT, Fx, Vec2Fx, WorldPos};
use game::one_bit::BitPage;
use game::text::Align;
use game::{Color, DrawItem, DrawList, FillShape, Screen, Space, SpriteId, View};

/// Input to [`Projector::project`].
pub struct Scene<'a> {
    pub list: &'a DrawList,
    pub view: View,
    pub screen: Screen,
    pub background: Option<Color>,
}

#[derive(Clone, Copy, Debug)]
enum PrimKind {
    Rect,
    Ellipse,
    Sprite {
        sprite: SpriteId,
        frame: u16,
        flip_x: bool,
    },
    Number {
        value: u32,
    },
    Text {
        item_idx: usize,
        align: Align,
    },
}

#[derive(Clone, Copy, Debug)]
struct Prim {
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    tia: u8,
    kind: PrimKind,
}

/// Reusable `DrawList` -> [`TiaFrame`] projector.
#[derive(Debug, Default)]
pub struct Projector {
    order: Vec<(Space, i8, usize)>,
    prims: Vec<Prim>,
}

impl Projector {
    pub fn new() -> Projector {
        Projector::default()
    }

    /// Converts `scene` into an authentic Atari 2600 [`TiaFrame`].
    pub fn project(&mut self, scene: &Scene<'_>, out: &mut TiaFrame) {
        out.clear();
        let mut bg = scene.background.and_then(color_to_tia).unwrap_or(0x00);

        self.order.clear();
        for (idx, (_, _, item)) in scene.list.items().iter().enumerate() {
            let space = scene.list.space(idx);
            let layer = item_layer(item);
            self.order.push((space, layer, idx));
        }
        // Compact insertion sort avoids pulling `liballoc`'s heavy `driftsort` into 6507 ROMs.
        for i in 1..self.order.len() {
            let mut j = i;
            while j > 0 && self.order[j - 1] > self.order[j] {
                self.order.swap(j - 1, j);
                j -= 1;
            }
        }

        let screen_size = [
            i64::from(scene.screen.size[0].max(1)),
            i64::from(scene.screen.size[1].max(1)),
        ];

        self.prims.clear();
        for &(space, _, idx) in &self.order {
            let (_, _, item) = &scene.list.items()[idx];
            extract_prim(item, idx, space, &scene.view, screen_size, &mut self.prims);
        }

        // 1. Any full-screen backdrop primitive sets `colubk` instead of filling playfield bits.
        let mut start_idx = 0;
        while let Some(prim) = self.prims.get(start_idx) {
            let w = prim.x1 - prim.x0;
            let h = prim.y1 - prim.y0;
            if matches!(prim.kind, PrimKind::Rect) && w >= 144 && h >= 168 {
                bg = prim.tia;
                start_idx += 1;
            } else {
                break;
            }
        }
        out.colubk = bg;

        let mut pf_color: Option<u8> = None;
        let mut p0_used = false;
        let mut p1_used = false;
        let mut m0_used = false;
        let mut m1_used = false;
        let mut bl_used = false;

        // First scan: find dominant playfield color from wide walls or text/numbers so Ball matching works.
        for prim in &self.prims[start_idx..] {
            if prim.tia == bg {
                continue;
            }
            let w = (prim.x1 - prim.x0).max(1);
            let h = (prim.y1 - prim.y0).max(1);
            let is_pf = matches!(prim.kind, PrimKind::Number { .. } | PrimKind::Text { .. })
                || w > 32
                || h > 64;
            if is_pf && pf_color.is_none() {
                pf_color = Some(prim.tia);
                break;
            }
        }

        // Second scan: assign compact foreground shapes/sprites to P0, P1, M0, M1, BL, and stamp the rest to PF.
        for i in start_idx..self.prims.len() {
            let prim = self.prims[i];
            match prim.kind {
                PrimKind::Number { value } => {
                    if prim.tia != bg && pf_color.is_none() {
                        pf_color = Some(prim.tia);
                    }
                    stamp_number(out, prim.x0, prim.y0, value, prim.tia != bg);
                    continue;
                }
                PrimKind::Text { item_idx, align } => {
                    if prim.tia != bg && pf_color.is_none() {
                        pf_color = Some(prim.tia);
                    }
                    if let (_, _, DrawItem::Text { text, .. } | DrawItem::StyledText { text, .. }) =
                        &scene.list.items()[item_idx]
                    {
                        stamp_glyphs(out, prim.x0, prim.y0, text, align, prim.tia != bg);
                    }
                    continue;
                }
                _ => {}
            }

            let x0 = prim.x0.clamp(0, WIDTH as i32);
            let y0 = prim.y0.clamp(0, HEIGHT as i32);
            let x1 = prim.x1.clamp(0, WIDTH as i32);
            let y1 = prim.y1.clamp(0, HEIGHT as i32);
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            let w = x1 - x0;
            let h = y1 - y0;

            // Eraser rectangle in background color clears playfield cells under it.
            if prim.tia == bg {
                fill_pf_rect(out, x0, y0, x1, y1, false);
                continue;
            }

            let compact = w <= 32 && h <= 64;
            let narrow_rect = matches!(prim.kind, PrimKind::Rect) && w <= 8 && h <= 32;

            // Try matching narrow projectile/pickup to M0, M1, or BL first when color matches or player slots are busy.
            if narrow_rect {
                if p0_used && !m0_used && prim.tia == out.colup0 {
                    assign_line_obj(&mut out.missile0, x0, y0, w, y1);
                    m0_used = true;
                    continue;
                }
                if p1_used && !m1_used && prim.tia == out.colup1 {
                    assign_line_obj(&mut out.missile1, x0, y0, w, y1);
                    m1_used = true;
                    continue;
                }
                if !bl_used && (pf_color == Some(prim.tia) || (p0_used && p1_used)) {
                    if pf_color.is_none() {
                        pf_color = Some(prim.tia);
                    }
                    assign_line_obj(&mut out.ball, x0, y0, w, y1);
                    bl_used = true;
                    continue;
                }
            }

            if compact && !p0_used {
                out.colup0 = prim.tia;
                rasterize_player(&mut out.player0, x0, y0, x1, y1, &prim.kind);
                p0_used = true;
                continue;
            }

            if compact && !p1_used {
                out.colup1 = prim.tia;
                rasterize_player(&mut out.player1, x0, y0, x1, y1, &prim.kind);
                p1_used = true;
                continue;
            }

            if narrow_rect && !m0_used {
                if !p0_used {
                    out.colup0 = prim.tia;
                }
                assign_line_obj(&mut out.missile0, x0, y0, w, y1);
                m0_used = true;
                continue;
            }

            if narrow_rect && !m1_used {
                if !p1_used {
                    out.colup1 = prim.tia;
                }
                assign_line_obj(&mut out.missile1, x0, y0, w, y1);
                m1_used = true;
                continue;
            }

            if narrow_rect && !bl_used {
                if pf_color.is_none() {
                    pf_color = Some(prim.tia);
                }
                assign_line_obj(&mut out.ball, x0, y0, w, y1);
                bl_used = true;
                continue;
            }

            // Otherwise rasterize onto the 40x48 asymmetric playfield.
            if pf_color.is_none() {
                pf_color = Some(prim.tia);
            }
            match &prim.kind {
                PrimKind::Ellipse => fill_pf_ellipse(out, x0, y0, x1, y1, true),
                _ => fill_pf_rect(out, x0, y0, x1, y1, true),
            }
        }

        out.colupf = pf_color.unwrap_or(0x0E);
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

fn map_point(pos: &WorldPos, space: Space, view: &View, screen_size: [i64; 2]) -> [i32; 2] {
    match space {
        Space::Screen => {
            if screen_size == [WIDTH as i64, HEIGHT as i64] && pos.chunk == [0, 0] {
                let half_one = Fx::ONE.raw() / 2;
                let x = pos.local[0].raw().saturating_add(half_one) >> 16;
                let y = pos.local[1].raw().saturating_add(half_one) >> 16;
                return [x.clamp(-4096, 4096), y.clamp(-4096, 4096)];
            }
            let rx = (i64::from(pos.chunk[0]) << CHUNK_SHIFT) + i64::from(pos.local[0].raw());
            let ry = (i64::from(pos.chunk[1]) << CHUNK_SHIFT) + i64::from(pos.local[1].raw());
            let one = i64::from(Fx::ONE.raw());
            let x =
                (rx * WIDTH as i64 + (screen_size[0] * one) / 2).div_euclid(screen_size[0] * one);
            let y =
                (ry * HEIGHT as i64 + (screen_size[1] * one) / 2).div_euclid(screen_size[1] * one);
            [x.clamp(-4096, 4096) as i32, y.clamp(-4096, 4096) as i32]
        }
        Space::World => {
            let c = view.center.rebase();
            let hh = i64::from(view.half_height.raw()).max(1);
            let span_y = 2 * hh;
            let span_x = (span_y * screen_size[0]).div_euclid(screen_size[1]).max(1);
            let dx_chunks = (i64::from(pos.chunk[0]) - i64::from(c.chunk[0])).clamp(-1024, 1024);
            let dy_chunks = (i64::from(pos.chunk[1]) - i64::from(c.chunk[1])).clamp(-1024, 1024);
            let dx = (dx_chunks << CHUNK_SHIFT) + i64::from(pos.local[0].raw())
                - i64::from(c.local[0].raw());
            let dy = (dy_chunks << CHUNK_SHIFT) + i64::from(pos.local[1].raw())
                - i64::from(c.local[1].raw());
            let px = (WIDTH as i64) / 2 + (dx * WIDTH as i64).div_euclid(span_x);
            let py = (HEIGHT as i64) / 2 - (dy * HEIGHT as i64).div_euclid(span_y);
            [px.clamp(-4096, 4096) as i32, py.clamp(-4096, 4096) as i32]
        }
    }
}

fn map_half(half: Vec2Fx, space: Space, view: &View, screen_size: [i64; 2]) -> [i32; 2] {
    if matches!(space, Space::Screen) && screen_size == [WIDTH as i64, HEIGHT as i64] {
        let half_one = Fx::ONE.raw() / 2;
        let px = (half.x.raw().saturating_abs().saturating_add(half_one)) >> 16;
        let py = (half.y.raw().saturating_abs().saturating_add(half_one)) >> 16;
        return [px.clamp(1, 4096), py.clamp(1, 4096)];
    }
    let hx = i64::from(half.x.raw()).abs();
    let hy = i64::from(half.y.raw()).abs();
    let one = i64::from(Fx::ONE.raw());
    match space {
        Space::Screen => {
            let px =
                (hx * WIDTH as i64 + (screen_size[0] * one) / 2).div_euclid(screen_size[0] * one);
            let py =
                (hy * HEIGHT as i64 + (screen_size[1] * one) / 2).div_euclid(screen_size[1] * one);
            [px.clamp(1, 4096) as i32, py.clamp(1, 4096) as i32]
        }
        Space::World => {
            let hh = i64::from(view.half_height.raw()).max(1);
            let span_y = 2 * hh;
            let span_x = (span_y * screen_size[0]).div_euclid(screen_size[1]).max(1);
            let px = (hx * WIDTH as i64 + span_x / 2).div_euclid(span_x);
            let py = (hy * HEIGHT as i64 + span_y / 2).div_euclid(span_y);
            [px.clamp(1, 4096) as i32, py.clamp(1, 4096) as i32]
        }
    }
}

fn extract_prim(
    item: &DrawItem,
    item_idx: usize,
    space: Space,
    view: &View,
    screen_size: [i64; 2],
    out: &mut Vec<Prim>,
) {
    match item {
        DrawItem::Rect {
            center,
            half,
            color,
        } => {
            let Some(tia) = color_to_tia(*color) else {
                return;
            };
            let [cx, cy] = map_point(center, space, view, screen_size);
            let [hx, hy] = map_half(*half, space, view, screen_size);
            out.push(Prim {
                x0: cx - hx,
                y0: cy - hy,
                x1: cx + hx,
                y1: cy + hy,
                tia,
                kind: PrimKind::Rect,
            });
        }
        DrawItem::RectEx {
            center,
            half,
            scale,
            color,
            ..
        } => {
            let Some(tia) = color_to_tia(*color) else {
                return;
            };
            let scaled = Vec2Fx::new(half.x * scale.x, half.y * scale.y);
            let [cx, cy] = map_point(center, space, view, screen_size);
            let [hx, hy] = map_half(scaled, space, view, screen_size);
            out.push(Prim {
                x0: cx - hx,
                y0: cy - hy,
                x1: cx + hx,
                y1: cy + hy,
                tia,
                kind: PrimKind::Rect,
            });
        }
        DrawItem::Circle {
            center,
            radius,
            color,
        } => {
            let Some(tia) = color_to_tia(*color) else {
                return;
            };
            let [cx, cy] = map_point(center, space, view, screen_size);
            let [rx, ry] = map_half(Vec2Fx::new(*radius, *radius), space, view, screen_size);
            out.push(Prim {
                x0: cx - rx,
                y0: cy - ry,
                x1: cx + rx,
                y1: cy + ry,
                tia,
                kind: PrimKind::Ellipse,
            });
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
            let tia = rgb_to_tia(color.r, color.g, color.b);
            let [cx, cy] = map_point(center, space, view, screen_size);
            let [hx, hy] = map_half(*half, space, view, screen_size);
            let kind = match shape {
                FillShape::Rect => PrimKind::Rect,
                FillShape::Ellipse => PrimKind::Ellipse,
            };
            out.push(Prim {
                x0: cx - hx,
                y0: cy - hy,
                x1: cx + hx,
                y1: cy + hy,
                tia,
                kind,
            });
        }
        DrawItem::Sprite {
            center,
            half,
            sprite,
            frame,
            flip_x,
            tint,
            ..
        }
        | DrawItem::SpriteRect {
            center,
            half,
            sprite,
            frame,
            flip_x,
            tint,
            ..
        } => {
            let Some(tia) = color_to_tia(*tint) else {
                return;
            };
            let [cx, cy] = map_point(center, space, view, screen_size);
            let [hx, hy] = map_half(*half, space, view, screen_size);
            out.push(Prim {
                x0: cx - hx,
                y0: cy - hy,
                x1: cx + hx,
                y1: cy + hy,
                tia,
                kind: PrimKind::Sprite {
                    sprite: *sprite,
                    frame: *frame,
                    flip_x: *flip_x,
                },
            });
        }
        DrawItem::SpriteEx {
            center,
            half,
            scale,
            sprite,
            frame,
            flip_x,
            tint,
            ..
        } => {
            let Some(tia) = color_to_tia(*tint) else {
                return;
            };
            let scaled = Vec2Fx::new(half.x * scale.x, half.y * scale.y);
            let [cx, cy] = map_point(center, space, view, screen_size);
            let [hx, hy] = map_half(scaled, space, view, screen_size);
            out.push(Prim {
                x0: cx - hx,
                y0: cy - hy,
                x1: cx + hx,
                y1: cy + hy,
                tia,
                kind: PrimKind::Sprite {
                    sprite: *sprite,
                    frame: *frame,
                    flip_x: *flip_x,
                },
            });
        }
        DrawItem::Number {
            pos, value, color, ..
        } => {
            let Some(tia) = color_to_tia(*color) else {
                return;
            };
            let [cx, cy] = map_point(pos, space, view, screen_size);
            out.push(Prim {
                x0: cx,
                y0: cy - 10,
                x1: cx,
                y1: cy + 10,
                tia,
                kind: PrimKind::Number { value: *value },
            });
        }
        DrawItem::Text {
            pos, color, align, ..
        }
        | DrawItem::StyledText {
            pos, color, align, ..
        } => {
            let Some(tia) = color_to_tia(*color) else {
                return;
            };
            let [px, py] = map_point(pos, space, view, screen_size);
            out.push(Prim {
                x0: px,
                y0: py,
                x1: px,
                y1: py + 20,
                tia,
                kind: PrimKind::Text {
                    item_idx,
                    align: *align,
                },
            });
        }
        _ => {}
    }
}

fn stamp_number(out: &mut TiaFrame, px: i32, py: i32, mut n: u32, on: bool) {
    if n == 0 {
        stamp_glyphs(out, px, py, "0", Align::Center, on);
        return;
    }
    let mut buf = [0_u8; 10];
    let mut at = 10;
    while n > 0 {
        at -= 1;
        buf[at] = b'0' + (n % 10) as u8;
        n /= 10;
    }
    if let Ok(s) = core::str::from_utf8(&buf[at..]) {
        stamp_glyphs(out, px, py, s, Align::Center, on);
    }
}

fn assign_line_obj(obj: &mut crate::tia::LineObject, x0: i32, y0: i32, w: i32, y1: i32) {
    let shift = if w <= 1 {
        0
    } else if w <= 2 {
        1
    } else if w <= 4 {
        2
    } else {
        3
    };
    obj.x = (x0.clamp(0, (WIDTH - 1) as i32)) as u8;
    obj.width_shift = shift;
    obj.enable_span(y0 as usize, y1 as usize);
}

fn rasterize_player(
    player: &mut PlayerSprite,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    kind: &PrimKind,
) {
    let w = (x1 - x0).max(1);
    let h = (y1 - y0).max(1);
    let (nusiz, scale) = if w <= 8 {
        (0x00, 1_i32)
    } else if w <= 16 {
        (0x05, 2_i32)
    } else {
        (0x07, 4_i32)
    };
    player.x = (x0.clamp(0, (WIDTH - 1) as i32)) as u8;
    player.nusiz = nusiz;
    player.reflect = false;
    let cols = ((w + scale - 1) / scale).clamp(1, 8);

    match kind {
        PrimKind::Ellipse => {
            // Integer ellipse equation inside `cols x h` local grid.
            let rx2 = cols * cols;
            let ry2 = h * h;
            let limit = rx2 * ry2;
            for y in y0..y1 {
                let mut row_bits = 0_u8;
                let dy = 2 * (y - y0) + 1 - h;
                for c in 0..cols {
                    let dx = 2 * c + 1 - cols;
                    if dx * dx * ry2 + dy * dy * rx2 <= limit {
                        row_bits |= 1_u8 << (7 - c);
                    }
                }
                if row_bits == 0 {
                    row_bits = 1_u8 << (7 - cols / 2);
                }
                player.lines[y as usize] |= row_bits;
            }
        }
        PrimKind::Sprite {
            sprite,
            frame,
            flip_x,
        } => {
            player.reflect = *flip_x;
            if let Some(rect) = sprite.rect(*frame)
                && let Some(&page_bytes) = sprite.atlas().pages.get(usize::from(rect.page))
                && let Some(bit_page) = BitPage::read(page_bytes)
            {
                for y in y0..y1 {
                    let sy = usize::from(rect.y)
                        + ((y - y0) as usize * usize::from(rect.h)) / (h as usize);
                    let row = bit_page.row(sy as u32);
                    let mut row_bits = 0_u8;
                    for c in 0..cols {
                        let sx = usize::from(rect.x)
                            + (c as usize * usize::from(rect.w)) / (cols as usize);
                        let block = (sx / 32) * 8;
                        let opaque = row
                            .get(block..block + 4)
                            .and_then(|b| b.first_chunk::<4>())
                            .map_or(0, |b| u32::from_be_bytes(*b));
                        if (opaque >> (31 - (sx % 32))) & 1 != 0 {
                            row_bits |= 1_u8 << (7 - c);
                        }
                    }
                    player.lines[y as usize] |= row_bits;
                }
                return;
            }
            let mask = (!0_u8) << (8 - cols as u8);
            for y in y0..y1 {
                player.lines[y as usize] |= mask;
            }
        }
        _ => {
            let mask = (!0_u8) << (8 - cols as u8);
            for y in y0..y1 {
                player.lines[y as usize] |= mask;
            }
        }
    }
}

fn fill_pf_rect(out: &mut TiaFrame, x0: i32, y0: i32, x1: i32, y1: i32, on: bool) {
    let c0 = (x0 / 4).clamp(0, PF_COLS as i32) as usize;
    let c1 = ((x1 + 3) / 4).clamp(0, PF_COLS as i32) as usize;
    let r0 = (y0 / 4).clamp(0, PF_ROWS as i32) as usize;
    let r1 = ((y1 + 3) / 4).clamp(0, PF_ROWS as i32) as usize;
    if c0 >= c1 || r0 >= r1 {
        return;
    }
    if c0 == 0 && c1 == PF_COLS {
        out.apply_pf_rows(r0, r1, [0xF0, 0xFF, 0xFF], [0xF0, 0xFF, 0xFF], on);
        return;
    }
    let mut left_mask = [0_u8; 3];
    let mut right_mask = [0_u8; 3];
    for c in c0..c1 {
        if c < 20 {
            let (reg_idx, mask) = pf_bit(c);
            left_mask[reg_idx] |= mask;
        } else {
            let (reg_idx, mask) = pf_bit(c - 20);
            right_mask[reg_idx] |= mask;
        }
    }
    out.apply_pf_rows(r0, r1, left_mask, right_mask, on);
}

fn fill_pf_ellipse(out: &mut TiaFrame, x0: i32, y0: i32, x1: i32, y1: i32, on: bool) {
    let c0 = (x0 / 4).clamp(0, PF_COLS as i32);
    let c1 = ((x1 + 3) / 4).clamp(0, PF_COLS as i32);
    let r0 = (y0 / 4).clamp(0, PF_ROWS as i32);
    let r1 = ((y1 + 3) / 4).clamp(0, PF_ROWS as i32);
    let w = (c1 - c0).max(1);
    let h = (r1 - r0).max(1);
    let rx2 = w * w;
    let ry2 = h * h;
    let limit = rx2 * ry2;
    for r in r0..r1 {
        let dy = 2 * (r - r0) + 1 - h;
        for c in c0..c1 {
            let dx = 2 * (c - c0) + 1 - w;
            if dx * dx * ry2 + dy * dy * rx2 <= limit {
                out.set_pf(c as usize, r as usize, on);
            }
        }
    }
}

fn stamp_glyphs(out: &mut TiaFrame, px: i32, py: i32, text: &str, align: Align, on: bool) {
    let line = text.lines().next().unwrap_or("");
    let count = line.chars().count() as i32;
    if count == 0 {
        return;
    }
    // Each 3x5 playfield glyph occupies 3 columns + 1 spacing column.
    let total_cols = count * 4 - 1;
    let anchor_col = px / 4;
    let start_col = match align {
        Align::Left => anchor_col,
        Align::Center => anchor_col - total_cols / 2,
        Align::Right => anchor_col - total_cols,
    };
    let start_row = (py / 4).clamp(0, (PF_ROWS as i32) - 5);

    for (idx, ch) in line.chars().enumerate() {
        let glyph = glyph_3x5(ch);
        let base_c = start_col + (idx as i32) * 4;
        for (gr, &bits) in glyph.iter().enumerate() {
            let r = start_row + gr as i32;
            if !(0..PF_ROWS as i32).contains(&r) {
                continue;
            }
            for gc in 0..3_i32 {
                if (bits >> (2 - gc)) & 1 != 0 {
                    let c = base_c + gc;
                    if (0..PF_COLS as i32).contains(&c) {
                        out.set_pf(c as usize, r as usize, on);
                    }
                }
            }
        }
    }
}

/// Compact 3x5 Atari 2600 playfield font (3 bits per row, MSB = left column).
const fn glyph_3x5(ch: char) -> [u8; 5] {
    match ch.to_ascii_uppercase() {
        '0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        '2' => [0b111, 0b001, 0b111, 0b100, 0b111],
        '3' => [0b111, 0b001, 0b111, 0b001, 0b111],
        '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        '5' => [0b111, 0b100, 0b111, 0b001, 0b111],
        '6' => [0b111, 0b100, 0b111, 0b101, 0b111],
        '7' => [0b111, 0b001, 0b010, 0b010, 0b010],
        '8' => [0b111, 0b101, 0b111, 0b101, 0b111],
        '9' => [0b111, 0b101, 0b111, 0b001, 0b111],
        'A' => [0b010, 0b101, 0b111, 0b101, 0b101],
        'B' => [0b110, 0b101, 0b110, 0b101, 0b110],
        'C' => [0b111, 0b100, 0b100, 0b100, 0b111],
        'D' => [0b110, 0b101, 0b101, 0b101, 0b110],
        'E' => [0b111, 0b100, 0b110, 0b100, 0b111],
        'F' => [0b111, 0b100, 0b110, 0b100, 0b100],
        'G' => [0b111, 0b100, 0b101, 0b101, 0b111],
        'H' => [0b101, 0b101, 0b111, 0b101, 0b101],
        'I' => [0b111, 0b010, 0b010, 0b010, 0b111],
        'J' => [0b001, 0b001, 0b001, 0b101, 0b111],
        'K' => [0b101, 0b101, 0b110, 0b101, 0b101],
        'L' => [0b100, 0b100, 0b100, 0b100, 0b111],
        'M' => [0b101, 0b111, 0b111, 0b101, 0b101],
        'N' => [0b111, 0b101, 0b101, 0b101, 0b101],
        'O' => [0b111, 0b101, 0b101, 0b101, 0b111],
        'P' => [0b111, 0b101, 0b111, 0b100, 0b100],
        'Q' => [0b111, 0b101, 0b101, 0b111, 0b001],
        'R' => [0b111, 0b101, 0b110, 0b101, 0b101],
        'S' => [0b111, 0b100, 0b111, 0b001, 0b111],
        'T' => [0b111, 0b010, 0b010, 0b010, 0b010],
        'U' => [0b101, 0b101, 0b101, 0b101, 0b111],
        'V' => [0b101, 0b101, 0b101, 0b101, 0b010],
        'W' => [0b101, 0b101, 0b111, 0b111, 0b101],
        'X' => [0b101, 0b101, 0b010, 0b101, 0b101],
        'Y' => [0b101, 0b101, 0b010, 0b010, 0b010],
        'Z' => [0b111, 0b001, 0b010, 0b100, 0b111],
        '-' => [0b000, 0b000, 0b111, 0b000, 0b000],
        ':' => [0b000, 0b010, 0b000, 0b010, 0b000],
        '!' => [0b010, 0b010, 0b010, 0b000, 0b010],
        '.' => [0b000, 0b000, 0b000, 0b000, 0b010],
        '+' => [0b000, 0b010, 0b111, 0b010, 0b000],
        '/' => [0b001, 0b001, 0b010, 0b100, 0b100],
        ' ' => [0; 5],
        _ => [0b111, 0b001, 0b010, 0b000, 0b010],
    }
}
