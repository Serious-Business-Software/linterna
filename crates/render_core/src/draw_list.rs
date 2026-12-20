//! Turns a game's draw list into sprite instances, interpolated between two ticks.

use crate::frame::{Frame, build_frame};
use crate::instance::SpriteInstance;
use crate::present::{Camera, lerp2, relative_units};
use crate::sprites::SpriteKind;
use fixed::{Angle, Fx, WorldPos};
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

/// The camera for a game's `View` on a screen whose edges are partly covered, such as a phone's camera housing and
/// home indicator (F-157). `safe` is the covered fraction of the screen at the left, top, right and bottom. The
/// world still fills the screen, but the view is fitted and centred inside the safe part, as `camera_for_view` fits
/// it to the whole screen. Fractions that are not finite or not in `0..0.45` count as zero.
pub fn camera_for_view_in(view: &View, aspect: f32, safe: [f32; 4]) -> Camera {
    let aspect = if aspect.is_finite() && aspect > 0.0 {
        aspect
    } else {
        16.0 / 9.0
    };
    let [l, t, r, b] = safe.map(|f| {
        if f.is_finite() && (0.0..0.45).contains(&f) {
            f
        } else {
            0.0
        }
    });
    if [l, t, r, b] == [0.0; 4] {
        return camera_for_view(view, aspect);
    }
    let (sw, sh) = (1.0 - l - r, 1.0 - t - b);
    let inner = camera_for_view(view, aspect * sw / sh);
    let half = [
        inner.half_extent_units[0] / sw,
        inner.half_extent_units[1] / sh,
    ];
    let raw = |units: f32| Fx((units * 65536.0).round() as i32);
    Camera {
        center: view.center.offset(fixed::Vec2Fx::new(
            raw((r - l) * half[0]),
            raw((t - b) * half[1]),
        )),
        half_extent_units: half,
    }
}

pub(crate) fn fx_units(v: Fx) -> f32 {
    v.0 as f32 / 65536.0
}

pub(crate) fn q4(units: f32) -> u16 {
    (units * 16.0).round().clamp(1.0, 65535.0) as u16
}

fn item_pos(item: &DrawItem) -> WorldPos {
    match item {
        DrawItem::Rect { center, .. }
        | DrawItem::RectEx { center, .. }
        | DrawItem::Circle { center, .. }
        | DrawItem::Sprite { center, .. }
        | DrawItem::SpriteRect { center, .. }
        | DrawItem::SpriteEx { center, .. }
        | DrawItem::Fill { center, .. }
        | DrawItem::Light { center, .. }
        | DrawItem::LightEx { center, .. }
        | DrawItem::Target { center, .. }
        | DrawItem::Video { center, .. } => *center,
        DrawItem::Polygon { origin, .. }
        | DrawItem::Polyline { origin, .. }
        | DrawItem::Mesh { origin, .. }
        | DrawItem::Occluder { origin, .. } => *origin,
        DrawItem::Number { pos, .. }
        | DrawItem::Text { pos, .. }
        | DrawItem::StyledText { pos, .. } => *pos,
    }
}

/// The item in `prev` with the same id, kind and space as item `i` of `curr`, if any.
fn previous<'a>(prev: &'a DrawList, curr: &DrawList, i: usize) -> Option<&'a DrawItem> {
    let (id, _, item) = &curr.items()[i];
    let same = |j: usize| {
        prev.items().get(j).filter(|e| {
            e.0 == *id && discriminant(&e.2) == discriminant(item) && prev.space(j) == curr.space(i)
        })
    };
    // Lists usually keep their order, so try the same index first and scan only on a miss.
    same(i)
        .or_else(|| (0..prev.items().len()).find_map(same))
        .map(|e| &e.2)
}

/// Where item `i` of `curr` draws relative to `camera`: moved by `t` from the item in `prev` with the same id, kind
/// and space, unless it is marked `snap` or has no such item.
pub(crate) fn place(
    prev: &DrawList,
    curr: &DrawList,
    i: usize,
    t: f32,
    camera: &Camera,
) -> [f32; 2] {
    let (_, snap, item) = &curr.items()[i];
    let now = relative_units(item_pos(item), camera.center);
    match previous(prev, curr, i) {
        Some(p) if !snap => lerp2(relative_units(item_pos(p), camera.center), now, t),
        _ => now,
    }
}

/// Test seam for rule 21 of the skeletal animation contract: the points `build_frame` draws for `curr`'s mesh
/// item `i` at fraction `t`, as offsets from its origin in units. Each point moves by `t` from the matching item in
/// `prev` (same id, kind and space) when that mesh has the same sprite, frame, point count and indices; a `snap`
/// mesh, or one with no such match, draws its own points. `None` when item `i` is not a mesh.
pub fn interpolated_mesh_points(
    prev: &DrawList,
    curr: &DrawList,
    i: usize,
    t: f32,
) -> Option<Vec<[f32; 2]>> {
    let (_, snap, item) = curr.items().get(i)?;
    let DrawItem::Mesh {
        sprite,
        frame,
        points,
        indices,
        ..
    } = item
    else {
        return None;
    };
    let units = |p: &fixed::Vec2Fx| [fx_units(p.x), fx_units(p.y)];
    let before = previous(prev, curr, i)
        .filter(|_| !snap)
        .and_then(|p| match p {
            DrawItem::Mesh {
                sprite: s,
                frame: f,
                points: q,
                indices: ix,
                ..
            } if s == sprite && f == frame && q.len() == points.len() && ix == indices => Some(q),
            _ => None,
        });
    Some(match before {
        Some(q) => q
            .iter()
            .zip(points)
            .map(|(a, b)| lerp2(units(a), units(b), t))
            .collect(),
        None => points.iter().map(units).collect(),
    })
}

fn angle_of(item: &DrawItem) -> Option<Angle> {
    match item {
        DrawItem::RectEx { angle, .. }
        | DrawItem::SpriteEx { angle, .. }
        | DrawItem::Target { angle, .. }
        | DrawItem::Video { angle, .. } => Some(*angle),
        _ => None,
    }
}

/// The angle of item `i` of `curr` at `t`, taking the shortest arc from the matching item in `prev`.
pub(crate) fn place_angle(prev: &DrawList, curr: &DrawList, i: usize, t: f32) -> Option<Angle> {
    let (_, snap, item) = &curr.items()[i];
    let now = angle_of(item)?;
    let before = previous(prev, curr, i).and_then(angle_of);
    match before {
        Some(a) if !*snap => Some(lerp_angle(a, now, t)),
        _ => Some(now),
    }
}

/// Interpolates angles along the shorter arc. A half turn keeps the clockwise tie of `shortest_delta`.
pub(crate) fn lerp_angle(a: Angle, b: Angle, t: f32) -> Angle {
    let bits = f64::from(a.bits()) + a.shortest_delta(b) as f64 * f64::from(t);
    Angle((bits.round() as i64).rem_euclid(1 << 32) as u32)
}

/// Clears `out` and fills it with the shape instances of `curr` (sprites are left out; see `build_frame`), ordered
/// and interpolated as `build_frame` does. `Color::Clear` items are not drawn.
pub fn build_draw_list(
    prev: &DrawList,
    curr: &DrawList,
    t: f32,
    camera: &Camera,
    out: &mut Vec<SpriteInstance>,
) {
    let mut frame = Frame::default();
    build_frame(prev, curr, t, camera, &mut frame);
    out.clear();
    out.extend_from_slice(&frame.shapes);
}

/// Pushes the instances of a shape item drawn at `rel`; a sprite, text or light pushes nothing.
pub(crate) fn push_shape(
    camera: &Camera,
    out: &mut Vec<SpriteInstance>,
    rel: [f32; 2],
    item: &DrawItem,
) {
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
        DrawItem::Sprite { .. }
        | DrawItem::SpriteRect { .. }
        | DrawItem::SpriteEx { .. }
        | DrawItem::RectEx { .. }
        | DrawItem::Text { .. }
        | DrawItem::StyledText { .. }
        | DrawItem::Fill { .. }
        | DrawItem::Light { .. }
        | DrawItem::LightEx { .. }
        | DrawItem::Occluder { .. }
        | DrawItem::Target { .. }
        | DrawItem::Video { .. }
        | DrawItem::Polygon { .. }
        | DrawItem::Polyline { .. }
        | DrawItem::Mesh { .. } => {}
    }
}

/// The decimal digits of `v`, most significant first, and how many there are (0 gives one digit).
pub(crate) fn decimal_digits(mut v: u32) -> ([u8; 10], usize) {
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
    // A `Color::Rgba` shape is drawn as fills instead (`frame::push_lowered_shape`), so it has no shape instance.
    let tint = match color.palette_index() {
        Some(n) if n != 0 => n,
        _ => return,
    };
    if !visible(camera, rel, half) {
        return;
    }
    out.push(SpriteInstance::with_half(
        rel,
        kind,
        tint,
        [q4(half[0]), q4(half[1])],
    ));
}

/// Whether a quad at `rel` with `half` extents overlaps the camera's view.
pub(crate) fn visible(camera: &Camera, rel: [f32; 2], half: [f32; 2]) -> bool {
    rel[0].abs() <= camera.half_extent_units[0] + half[0]
        && rel[1].abs() <= camera.half_extent_units[1] + half[1]
}
