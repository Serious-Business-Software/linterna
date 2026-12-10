//! Host-owned presentation, keyed by widget id, never serialized into state: hover, the pressed widget, scroll
//! offsets, the drag ghost, the edit buffer and the tooltip. Layout reads only the scroll offsets.

use crate::Layout;
use fixed::{Fx, Vec2Fx};
use game::WidgetId;
use game::widget::{Role, UiTree};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UiView {
    scroll: BTreeMap<WidgetId, [Fx; 2]>,
    pub(crate) tooltip: Option<WidgetId>,
    pub(crate) drag: Option<(WidgetId, Vec2Fx)>,
    pub(crate) edit: Option<(WidgetId, String, String)>,
    pub(crate) hover: Option<WidgetId>,
    pub(crate) pressed: Option<WidgetId>,
    /// The focus the scroll offsets were last moved to show.
    pub(crate) revealed: Option<WidgetId>,
}

impl UiView {
    pub fn new() -> UiView {
        UiView::default()
    }

    /// How far the scroll area `id` is scrolled, in virtual pixels right and down; zero when never scrolled.
    /// Layout clamps it to the content.
    pub fn scroll(&self, id: WidgetId) -> [Fx; 2] {
        self.scroll.get(&id).copied().unwrap_or([Fx::ZERO; 2])
    }

    /// The widget whose tooltip shows, after a 300 ms touch hold on it.
    pub fn tooltip(&self) -> Option<WidgetId> {
        self.tooltip
    }

    /// The slot being dragged and where its ghost is, in Q16 virtual pixels.
    pub fn drag(&self) -> Option<(WidgetId, Vec2Fx)> {
        self.drag
    }

    /// The text field being edited, its uncommitted text and the IME composition in progress.
    pub fn edit(&self) -> Option<(WidgetId, &str, &str)> {
        self.edit
            .as_ref()
            .map(|(id, text, preedit)| (*id, text.as_str(), preedit.as_str()))
    }

    /// The widget under the mouse pointer, which draws in its hovered style.
    pub fn hover(&self) -> Option<WidgetId> {
        self.hover
    }

    /// The widget a held mouse button or a touch is pressing while over it, which draws in its pressed style.
    pub fn pressed(&self) -> Option<WidgetId> {
        self.pressed
    }

    pub fn set_scroll(&mut self, id: WidgetId, offset: [Fx; 2]) {
        self.scroll.insert(id, offset);
    }

    /// Sets scroll area `id`'s offset along `axis` (0 across, 1 down) to `raw` units.
    pub(crate) fn scroll_to(&mut self, id: WidgetId, axis: usize, raw: i64) {
        let mut offset = self.scroll(id);
        offset[axis] = Fx(raw.clamp(0, i64::from(i32::MAX)) as i32);
        self.set_scroll(id, offset);
    }
}

/// The offsets that show `focus` whole (Fixed rule 18): for each scroll area around it, innermost first, the offset
/// nearest `base` (in raw units) that puts the widget inside the area's viewport, else `base`, held to the content.
/// Each is the area, its axis and the offset.
pub(crate) fn reveal(
    tree: &UiTree,
    layout: &Layout,
    focus: WidgetId,
    base: impl Fn(WidgetId) -> i64,
) -> Vec<(WidgetId, usize, i64)> {
    let Some(i) = tree.index(focus) else {
        return Vec::new();
    };
    let widgets = tree.widgets();
    let raw = |k: usize| {
        let r = layout.rect_at(k);
        [r.x, r.y, r.w, r.h].map(|v| i64::from(v.0))
    };
    let mut r = raw(i);
    let mut out = Vec::new();
    let mut up = widgets[i].parent;
    while let Some(p) = up {
        up = widgets[p].parent;
        let scrolls = matches!(widgets[p].role, Role::Scroll | Role::List);
        let Some((id, [axis, applied, max])) = widgets[p]
            .id
            .filter(|_| scrolls)
            .and_then(|id| Some((id, layout.scrolled(id)?)))
        else {
            continue;
        };
        let (a, s) = (axis as usize, raw(p));
        // Where the widget starts in the area's content, and the offsets that show it whole.
        let start = r[a] - s[a] + applied;
        let (lo, hi) = (start + r[2 + a] - s[2 + a], start);
        let b = base(id);
        let offset = if lo > hi { b } else { b.clamp(lo, hi) }.clamp(0, max.max(0));
        r[a] += applied - offset;
        out.push((id, a, offset));
    }
    out
}
