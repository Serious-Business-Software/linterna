//! Turns a game's draw list into sprite instances, interpolated between two ticks.

use crate::instance::SpriteInstance;
use crate::present::{Camera, lerp2, relative_units};
use crate::sprites::SpriteKind;
use fixed::{Fx, WorldPos};
use game::{Color, DrawItem, DrawList, View};
use std::mem::discriminant;

/// The camera for a game's `View`. Pixels stay square: the half height is `view.half_height` and the half width
/// is the half height times `aspect`, but never less than the half height times 16/9. When the window is narrower
/// than 16:9 both extents grow together, so the whole 16:9 box around the view centre is always visible.
/// `aspect` should be finite and positive; anything else (zero, negative, NaN, infinite) is treated as 16/9.
pub fn camera_for_view(view: &View, aspect: f32) -> Camera {
    let aspect = if aspect.is_finite() && aspect > 0.0 {
        aspect
    } else {
        16.0 / 9.0
    };
    let half_h = fx_units(view.half_height);
    let half_w = (half_h * aspect).max(half_h * 16.0 / 9.0);
    Camera {
        center: view.center,
        half_extent_units: [half_w, half_w / aspect],
    }
}

fn fx_units(v: Fx) -> f32 {
    v.0 as f32 / 65536.0
}

fn q4(units: f32) -> u16 {
    (units * 16.0).round().clamp(1.0, 65535.0) as u16
}

fn item_pos(item: &DrawItem) -> WorldPos {
    match item {
        DrawItem::Rect { center, .. }
        | DrawItem::Circle { center, .. }
        | DrawItem::Sprite { center, .. } => *center,
        DrawItem::Number { pos, .. } => *pos,
    }
}

/// Clears `out` and fills it, in list order, with the visible items of `curr`. An item moves from the position of
/// the item in `prev` with the same id and the same kind, by `t`, unless it is marked `snap` or has no such item.
/// `Color::Clear` items are not drawn.
pub fn build_draw_list(
    prev: &DrawList,
    curr: &DrawList,
    t: f32,
    camera: &Camera,
    out: &mut Vec<SpriteInstance>,
) {
    out.clear();
    for (i, (id, snap, item)) in curr.items().iter().enumerate() {
        let now = relative_units(item_pos(item), camera.center);
        let same =
            |e: &&(u32, bool, DrawItem)| e.0 == *id && discriminant(&e.2) == discriminant(item);
        // Lists usually keep their order, so try the same index first and scan only on a miss.
        let before = prev
            .items()
            .get(i)
            .filter(same)
            .or_else(|| prev.items().iter().find(same));
        let rel = match before {
            Some((_, _, p)) if !snap => lerp2(relative_units(item_pos(p), camera.center), now, t),
            _ => now,
        };
        match item {
            DrawItem::Rect { half, color, .. } => {
                let h = [fx_units(half.x), fx_units(half.y)];
                push(camera, out, rel, h, SpriteKind::Square as u8, *color);
            }
            DrawItem::Circle { radius, color, .. } => {
                // The disc sprite has radius 15 px in a 32 px quad, so it draws at 15/16 of `radius`.
                let r = fx_units(*radius);
                push(camera, out, rel, [r, r], SpriteKind::Disc as u8, *color);
            }
            DrawItem::Number {
                value,
                digit_height,
                color,
                ..
            } => {
                let h = fx_units(*digit_height);
                let (digits, n) = decimal_digits(*value);
                let step = h * 0.8;
                let first = -step * (n - 1) as f32 / 2.0;
                for (i, d) in digits[..n].iter().enumerate() {
                    let at = [rel[0] + first + step * i as f32, rel[1]];
                    let kind = SpriteKind::Digit0 as u8 + d;
                    push(camera, out, at, [h * 0.3, h * 0.5], kind, *color);
                }
            }
            // Drawn by the atlas pipeline, not as a shape.
            DrawItem::Sprite { .. } => {}
        }
    }
}

/// The decimal digits of `v`, most significant first, and how many there are (0 gives one digit).
fn decimal_digits(mut v: u32) -> ([u8; 10], usize) {
    let mut rev = [0u8; 10];
    let mut n = 0;
    loop {
        rev[n] = (v % 10) as u8;
        v /= 10;
        n += 1;
        if v == 0 {
            break;
        }
    }
    let mut out = [0u8; 10];
    for i in 0..n {
        out[i] = rev[n - 1 - i];
    }
    (out, n)
}

fn push(
    camera: &Camera,
    out: &mut Vec<SpriteInstance>,
    rel: [f32; 2],
    half: [f32; 2],
    kind: u8,
    color: Color,
) {
    if color == Color::Clear
        || rel[0].abs() > camera.half_extent_units[0] + half[0]
        || rel[1].abs() > camera.half_extent_units[1] + half[1]
    {
        return;
    }
    out.push(SpriteInstance::with_half(
        rel,
        kind,
        color as u8,
        [q4(half[0]), q4(half[1])],
    ));
}
