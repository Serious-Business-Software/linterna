//! The value widgets: the slider's track and knob, each tab with the open tab's bar, a slot's item at a whole
//! scale with its count, a text field's text, and a scroll area's bar.

use super::Scene;
use super::paint::{Painter, Px};
use super::widgets::{font, lines, named, whole};
use crate::layout::width_of;
use crate::{SCROLL_BAR, Style, WidgetState};
use game::Rgba;

/// The slider at `i`: its label over a 32 high track row, 8 below. The rail is the content box's width (the
/// track U-4's drags read), filled to the value, with a 12 wide knob centred on the value.
pub(crate) fn slider(p: &mut Painter, scene: &Scene, i: usize, c: Px, style: &Style) {
    let w = &scene.tree.widgets()[i];
    lines(p, scene, i, c, style.text, false);
    let Some(range) = w.range else { return };
    let row = c[1] + c[3] - 32;
    let (min, max) = (i64::from(range.min.raw()), i64::from(range.max.raw()));
    let at = if max > min {
        let v = (i64::from(w.value) - min).clamp(0, max - min);
        (i64::from(c[2]) * v / (max - min)) as i32
    } else {
        0
    };
    p.fill(
        [c[0], row + 12, c[2], 8],
        named(p, scene, "track", style.text),
    );
    p.fill(
        [c[0], row + 12, at, 8],
        named(p, scene, "accent", style.text),
    );
    let knob = [c[0] + at - 6, row, 12, 32];
    p.fill(knob, named(p, scene, "control", style.text));
    if let Some(edge) = style.border {
        p.border(knob, i32::from(style.border_width), edge);
    }
}

/// The tabs at `i`: each tab 40 wider than its label and 4 apart (as layout measures them and U-4's clicks
/// read), the open tab in the selected style, and a 4 high bar under the open tab.
pub(crate) fn tabs(p: &mut Painter, scene: &Scene, i: usize, state: WidgetState) {
    let w = &scene.tree.widgets()[i];
    let r = scene.rect(i);
    let Some(text) = scene.layout.text(i) else {
        return;
    };
    let Some(font) = font(p, text.px) else { return };
    let tall = (r[3] - 4).max(0);
    let line = whole(i64::from(font.line_height.raw()) + (1 << 16) - 1);
    let mut x = r[0];
    for (k, label) in text.lines.iter().enumerate() {
        let wide = whole(width_of(font, label)) + 40;
        let open = k as i32 == w.value;
        let look = if open && state != WidgetState::Disabled {
            WidgetState::Selected
        } else {
            state
        };
        let style = p.theme.style(w.role, w.class, look, scene.env.contrast);
        p.frame([x, r[1], wide, tall], &style);
        p.text(
            x + 20,
            r[1] + (tall - line).max(0) / 2,
            label,
            text.px,
            style.text,
        );
        if open {
            let bar = named(p, scene, "focus", style.text);
            p.fill([x, r[1] + tall, wide, 4], bar);
        }
        x += wide + 4;
    }
}

/// The slot at `i`: its item's frame at the largest whole scale that fits its content box, centred, and its
/// count in `small` text at the bottom right when more than one.
pub(crate) fn slot(p: &mut Painter, scene: &Scene, i: usize, c: Px, style: &Style) {
    let w = &scene.tree.widgets()[i];
    let Some(item) = w.slot else { return };
    if let Some(f) = item.sprite.rect(item.frame) {
        let (fw, fh) = (i32::from(f.w).max(1), i32::from(f.h).max(1));
        let scale = (c[2] / fw).min(c[3] / fh).max(1);
        let (sw, sh) = (fw * scale, fh * scale);
        let at = [c[0] + (c[2] - sw) / 2, c[1] + (c[3] - sh) / 2, sw, sh];
        p.sprite(at, item.sprite, item.frame);
    }
    if item.count > 1 {
        let px = p.theme.text_px("small", scene.env.text_scale);
        let Some(small) = font(p, px) else { return };
        let count = item.count.to_string();
        let wide = whole(width_of(small, &count));
        let tall = whole(i64::from(small.line_height.raw()) + (1 << 16) - 1);
        let r = scene.rect(i);
        p.text(
            r[0] + r[2] - 4 - wide,
            r[1] + r[3] - 4 - tall,
            &count,
            px,
            style.text,
        );
    }
}

/// The text field at `i`: the text being edited (with a caret) or its value, left in the content box and
/// vertically centred; text wider than the box shows its end.
pub(crate) fn field(p: &mut Painter, scene: &Scene, i: usize, c: Px, style: &Style) {
    let w = &scene.tree.widgets()[i];
    let Some(text) = scene.layout.text(i) else {
        return;
    };
    let Some(font) = font(p, text.px) else { return };
    let editing = scene.view.edit().filter(|e| Some(e.0) == w.id);
    let mut shown: String = match editing {
        Some((_, typed, composing)) => format!("{typed}{composing}"),
        None => w.text.clone().unwrap_or_default(),
    };
    while !shown.is_empty() && whole(width_of(font, &shown)) > c[2] {
        shown.remove(0);
    }
    let tall = whole(i64::from(font.line_height.raw()) + (1 << 16) - 1);
    let y = c[1] + (c[3] - tall).max(0) / 2;
    p.text(c[0], y, &shown, text.px, style.text);
    if editing.is_some() {
        let x = (c[0] + whole(width_of(font, &shown))).min(c[0] + c[2] - 2);
        p.fill([x, y, 2, tall], style.text);
    }
}

/// A scroll area's bar, `SCROLL_BAR` wide in the column its layout reserved at its content box's far edge (inside
/// its padding), exactly when layout reserved it (its content overflows the content box): a track along the
/// content box and a thumb as long as the content box's share of the content, where the visible part is.
pub(crate) fn scroll_bar(p: &mut Painter, scene: &Scene, i: usize, text: Rgba) {
    let w = &scene.tree.widgets()[i];
    let Some([axis, offset, max]) = w.id.and_then(|id| scene.layout.scrolled(id)) else {
        return;
    };
    let r = scene.rect(i);
    let pad = w.padding.map(i32::from);
    // The content box: top, right, bottom, left padding inside the rectangle.
    let c = [
        r[0] + pad[3],
        r[1] + pad[0],
        r[2] - pad[1] - pad[3],
        r[3] - pad[0] - pad[2],
    ];
    let axis = axis as usize;
    let view = i64::from(c[2 + axis]);
    let (offset, max) = (offset >> 16, max >> 16);
    if max <= 0 || view <= 0 {
        return;
    }
    let total = view + max;
    let thumb = (view * view / total).max(6);
    let start = (offset.clamp(0, max) * (view - thumb) / max) as i32;
    let (thumb, view, b) = (thumb as i32, view as i32, SCROLL_BAR);
    let (track, bar) = if axis == 1 {
        let x = c[0] + c[2] - b;
        ([x, c[1], b, view], [x, c[1] + start, b, thumb])
    } else {
        let y = c[1] + c[3] - b;
        ([c[0], y, view, b], [c[0] + start, y, thumb, b])
    };
    p.fill(track, named(p, scene, "track", text));
    p.fill(bar, named(p, scene, "edge", text));
}
