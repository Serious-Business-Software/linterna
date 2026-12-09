//! Hit testing for pointer and touch input (Fixed rule 10): which widget an action may reach under a point.
//! Only widgets an action can reach are targets (focusable, enabled, in scope); modals are above screens, and
//! later widgets above earlier ones. Each target's rectangle is the part visible in its scroll viewport.

use super::flow::px;
use super::scroll::intersect;
use super::text::width_of;
use super::{Layout, UiRect};
use fixed::Vec2Fx;
use game::WidgetId;
use game::text::FontId;
use game::widget::{Role, UiTree};

/// The widget under a point: its visible rectangle and its touch area, in virtual pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    pub id: WidgetId,
    pub rect: UiRect,
    pub touch_rect: UiRect,
}

/// One widget a pointer may reach, with left, top, right and bottom edges in raw units.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Target {
    id: WidgetId,
    rect: [i64; 4],
    touch: [i64; 4],
}

fn edges(r: [i64; 4]) -> [i64; 4] {
    [r[0], r[1], r[0] + r[2], r[1] + r[3]]
}

fn rect(e: [i64; 4]) -> UiRect {
    UiRect::raw([e[0], e[1], e[2] - e[0], e[3] - e[1]])
}

/// Every target in paint order, bottom first.
pub(crate) fn targets(
    tree: &UiTree,
    rects: &[[i64; 4]],
    clips: &[Option<[i64; 4]>],
) -> Vec<Target> {
    let widgets = tree.widgets();
    let root = |mut i: usize| {
        while let Some(p) = widgets[i].parent {
            i = p;
        }
        i
    };
    let mut found: Vec<(bool, usize)> = tree
        .focus_order()
        .iter()
        .filter_map(|&id| tree.index(id))
        .map(|i| (widgets[root(i)].role == Role::Modal, i))
        .collect();
    found.sort_unstable();
    found
        .iter()
        .filter_map(|&(_, i)| {
            let r = clips[i].map_or(rects[i], |c| intersect(rects[i], c));
            let id = widgets[i].id?;
            (r[2] > 0 && r[3] > 0).then(|| Target {
                id,
                rect: edges(r),
                touch: edges(r),
            })
        })
        .collect()
}

impl Layout {
    /// The topmost target under `p` (Q16 virtual pixels). For a touch, a point on no widget's own rectangle may
    /// still reach a widget by its touch area.
    pub fn hit(&self, p: Vec2Fx, touch: bool) -> Option<Hit> {
        let (x, y) = (i64::from(p.x.raw()), i64::from(p.y.raw()));
        let inside = |e: [i64; 4]| x >= e[0] && x < e[2] && y >= e[1] && y < e[3];
        let mut found = self.targets.iter().rev().find(|t| inside(t.rect));
        if found.is_none() && touch {
            found = self.targets.iter().rev().find(|t| inside(t.touch));
        }
        found.map(|t| Hit {
            id: t.id,
            rect: rect(t.rect),
            touch_rect: rect(t.touch),
        })
    }
}

/// The tab of tabs widget `id` under `p`, by its laid-out labels (each 40 wider than its text, 4 apart).
pub(crate) fn tab_at(tree: &UiTree, layout: &Layout, id: WidgetId, p: Vec2Fx) -> Option<i32> {
    let r = layout.rect(id)?;
    let text = layout.text(tree.index(id)?)?;
    let font = FontId::DEFAULT.font().size(text.px)?;
    let mut x = i64::from(p.x.raw()) - i64::from(r.x.raw());
    for (k, line) in text.lines.iter().enumerate() {
        let w = width_of(font, line) + px(40);
        if (0..w).contains(&x) {
            return Some(k as i32);
        }
        x -= w + px(4);
    }
    None
}
