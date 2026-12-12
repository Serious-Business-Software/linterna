//! Presentation from the pointer (Fixed rule 18): the hovered widget, with a cue each time a new one is hovered
//! while no button is held; the wheel scrolling the scroll area under the pointer; and the scroll offsets moved
//! the least that shows a newly focused widget whole. Nothing here reaches `Inputs`.

use super::{Cx, UiCue, UiPointer};
use crate::UiView;
use crate::layout::PX;
use crate::view::reveal;
use game::WidgetId;

/// Virtual pixels one wheel notch scrolls; a positive notch scrolls up.
const NOTCH: i64 = 40;

/// The widget under the pointer becomes the hover; a new one cues when no button is held.
pub(crate) fn hover(cx: &mut Cx, view: &mut UiView, p: UiPointer) {
    let now = p
        .pos
        .filter(|&pos| cx.layout.on_screen(pos))
        .and_then(|pos| cx.layout.hit(pos, false))
        .map(|h| h.id);
    if now != view.hover {
        if let (Some(id), 0) = (now, p.buttons) {
            cx.cues.push(UiCue::Hover(id));
        }
        view.hover = now;
    }
}

/// The wheel scrolls the topmost scroll area in scope whose visible part is under the pointer.
pub(crate) fn wheel(cx: &mut Cx, view: &mut UiView, p: UiPointer) {
    let Some(pos) = p
        .pos
        .filter(|&pos| p.wheel != 0 && cx.layout.on_screen(pos))
    else {
        return;
    };
    let (x, y) = (i64::from(pos.x.raw()), i64::from(pos.y.raw()));
    let widgets = cx.tree.widgets();
    let scope = cx.tree.scope().and_then(|id| cx.tree.index(id));
    let inside = |mut i: usize| loop {
        if Some(i) == scope {
            return true;
        }
        match widgets[i].parent {
            Some(p) => i = p,
            None => return scope.is_none(),
        }
    };
    let found = (0..widgets.len()).rev().find_map(|i| {
        let id = widgets[i].id?;
        let scrolled = cx.layout.scrolled(id)?;
        let r = cx.layout.rect_at(i);
        let clip = cx.layout.clip(i).unwrap_or(r);
        let [l, t, w, h] = [r.x, r.y, r.w, r.h].map(|v| i64::from(v.0));
        let [cl, ct, cw, ch] = [clip.x, clip.y, clip.w, clip.h].map(|v| i64::from(v.0));
        let over = (l.max(cl)..(l + w).min(cl + cw)).contains(&x)
            && (t.max(ct)..(t + h).min(ct + ch)).contains(&y);
        (over && inside(i)).then_some((id, scrolled))
    });
    let Some((id, [axis, applied, max])) = found else {
        return;
    };
    let offset = (applied - i64::from(p.wheel) * NOTCH * PX).clamp(0, max.max(0));
    if offset != applied {
        view.scroll_to(id, axis as usize, offset);
        cx.cues.push(UiCue::Scroll(id));
    }
}

/// When the focus has moved to a widget in the tree, its scroll areas move the least that shows it whole.
pub(crate) fn keep_visible(cx: &Cx, view: &mut UiView, focus: Option<WidgetId>) {
    if focus == view.revealed || focus.is_some_and(|id| cx.tree.index(id).is_none()) {
        return;
    }
    view.revealed = focus;
    let Some(focus) = focus else { return };
    let now = |id| cx.layout.scrolled(id).map_or(0, |s| s[1]);
    for (id, axis, offset) in reveal(cx.tree, cx.layout, focus, now) {
        view.scroll_to(id, axis, offset);
    }
}
