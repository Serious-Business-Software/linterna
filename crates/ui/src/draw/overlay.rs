//! What draws over the widgets (Clarifications, not layout): the tooltip, `small` text with 8, 12, 8, 12
//! around it, at most 360 wide, 8 below its widget and moved into the safe area, in layer 126; and the drag
//! ghost, the dragged slot's item 64 by 64 under the pointer, in layer 127.

use super::Scene;
use super::paint::Painter;
use super::widgets::{font, whole};
use super::{GHOST_LAYER, TOOLTIP_LAYER};
use crate::WidgetState;
use crate::layout::width_of;
use fixed::Fx;
use game::text::{Align, layout};

/// The tooltip of the widget `UiView::tooltip` names, if it has one.
pub(crate) fn tooltip(p: &mut Painter, scene: &Scene) {
    let Some(i) = scene.view.tooltip().and_then(|id| scene.tree.index(id)) else {
        return;
    };
    let Some(tip) = scene.tree.widgets()[i].tooltip.as_ref() else {
        return;
    };
    let text = scene.strings.text(tip);
    let px = p.theme.text_px("small", scene.env.text_scale);
    let Some(small) = font(p, px) else { return };
    let chars: Vec<char> = text.chars().collect();
    let laid = layout(small, &text, Some(Fx((360 - 24) << 16)), Align::Left);
    let lines: Vec<String> = laid
        .lines
        .iter()
        .map(|l| chars[l.start..l.end].iter().collect())
        .collect();
    let line = i64::from(small.line_height.raw());
    let wide = lines
        .iter()
        .map(|l| whole(width_of(small, l)))
        .max()
        .unwrap_or(0);
    let tall = whole(line * lines.len() as i64 + (1 << 16) - 1);
    let (w, h) = (wide + 24, tall + 16);
    let r = scene.rect(i);
    let safe = scene.env.safe_area;
    let (left, top) = (i32::from(safe.left), i32::from(safe.top));
    let [sw, sh] = scene.env.screen.size.map(i32::from);
    let right = sw - i32::from(safe.right) - w;
    let bottom = sh - i32::from(safe.bottom) - h;
    let x = r[0].min(right).max(left);
    let y = (r[1] + r[3] + 8).min(bottom).max(top);
    (p.layer, p.clip) = (TOOLTIP_LAYER, None);
    let style = p
        .theme
        .style_for("tooltip", None, WidgetState::Normal, scene.env.contrast);
    p.frame([x, y, w, h], &style);
    for (k, s) in lines.iter().enumerate() {
        p.text(x + 12, y + 8 + whole(line * k as i64), s, px, style.text);
    }
}

/// The ghost of the slot `UiView::drag` names, centred on the pointer.
pub(crate) fn ghost(p: &mut Painter, scene: &Scene) {
    let Some((id, at)) = scene.view.drag() else {
        return;
    };
    let Some(item) = scene.tree.get(id).and_then(|w| w.slot) else {
        return;
    };
    let (x, y) = (at.x.raw() >> 16, at.y.raw() >> 16);
    (p.layer, p.clip) = (GHOST_LAYER, None);
    p.sprite([x - 32, y - 32, 64, 64], item.sprite, item.frame);
}
