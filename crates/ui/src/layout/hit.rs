//! Hit testing for pointer and touch input (Fixed rule 10): which widget an action may reach under a point.
//! Only widgets an action can reach are targets (focusable, enabled, in scope); modals are above screens, and
//! later widgets above earlier ones. Each target's rectangle is the part visible in its scroll viewport.

use super::flow::{floor_px, px};
use super::scroll::intersect;
use super::{Layout, UiRect};
use fixed::Vec2Fx;
use game::widget::{Role, UiTree};
use game::{UiAction, WidgetId};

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
    least: u16,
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
        .filter(|&i| widgets[i].role != Role::Element)
        .map(|i| (widgets[root(i)].role == Role::Modal, i))
        .collect();
    found.sort_unstable();
    let mut list: Vec<(Target, Option<[i64; 4]>)> = found
        .iter()
        .filter_map(|&(_, i)| {
            let r = clips[i].map_or(rects[i], |c| intersect(rects[i], c));
            let id = widgets[i].id?;
            let target = Target {
                id,
                rect: edges(r),
                touch: edges(r),
            };
            (r[2] > 0 && r[3] > 0).then_some((target, clips[i].map(edges)))
        })
        .collect();
    let reals: Vec<[i64; 4]> = list.iter().map(|(t, _)| t.rect).collect();
    for (k, (t, clip)) in list.iter_mut().enumerate() {
        let mut e = grow(t.rect, px(i32::from(least)));
        for (j, &o) in reals.iter().enumerate() {
            if j != k {
                e = cut(e, t.rect, o);
            }
        }
        if let Some(c) = *clip {
            e = [
                e[0].max(c[0]),
                e[1].max(c[1]),
                e[2].min(c[2]),
                e[3].min(c[3]),
            ];
        }
        t.touch = e;
    }
    list.into_iter().map(|(t, _)| t).collect()
}

/// `e` grown about its centre to at least `least` by `least` (raw units; the screen's touch target).
fn grow(e: [i64; 4], least: i64) -> [i64; 4] {
    let mut out = e;
    for a in 0..2 {
        let len = e[a + 2] - e[a];
        if len < least {
            out[a] = e[a] - floor_px((least - len).div_euclid(2));
            out[a + 2] = out[a] + least;
        }
    }
    out
}

fn overlaps(a: [i64; 4], b: [i64; 4]) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

/// Touch area `e` of a widget whose own rectangle is `own`, cut back so it does not cover `other`: on the side
/// `other` lies, keeping the most area (a horizontal cut on a tie).
fn cut(e: [i64; 4], own: [i64; 4], other: [i64; 4]) -> [i64; 4] {
    if !overlaps(e, other) || overlaps(own, other) {
        return e;
    }
    let mut options = Vec::new();
    if other[0] >= own[2] {
        options.push([e[0], e[1], e[2].min(other[0]), e[3]]);
    }
    if other[2] <= own[0] {
        options.push([e[0].max(other[2]), e[1], e[2], e[3]]);
    }
    if other[1] >= own[3] {
        options.push([e[0], e[1], e[2], e[3].min(other[1])]);
    }
    if other[3] <= own[1] {
        options.push([e[0], e[1].max(other[3]), e[2], e[3]]);
    }
    let area = |r: &[i64; 4]| (r[2] - r[0]) * (r[3] - r[1]);
    options.into_iter().rev().max_by_key(area).unwrap_or(e)
}

impl Layout {
    /// The area where a touch reaches the widget `id`, if it takes any.
    pub fn touch_area(&self, id: WidgetId) -> Option<UiRect> {
        let [left, top, right, bottom] = self.targets.iter().find(|t| t.id == id)?.touch;
        Some(UiRect::raw([left, top, right - left, bottom - top]))
    }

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

/// The tab of tabs widget `id` under `p`, reusing its stored per-tab rectangles.
pub(crate) fn tab_at(_tree: &UiTree, layout: &Layout, id: WidgetId, p: Vec2Fx) -> Option<i32> {
    let tabs = layout.tab_rects(id)?;
    let x = i64::from(p.x.raw());
    for (k, r) in tabs.iter().enumerate() {
        let left = i64::from(r.x.raw());
        let right = left + i64::from(r.w.raw());
        if (left..right).contains(&x) {
            return Some(k as i32);
        }
    }
    None
}

/// The value of slider `id` under `p`, snapped by Fixed rule 3: the track is its content box (inside the theme's
/// 8 pixels and the widget's own padding), its left edge the minimum and its right edge the maximum.
pub(crate) fn slider_at(tree: &UiTree, layout: &Layout, id: WidgetId, p: Vec2Fx) -> Option<i32> {
    let w = tree.get(id)?;
    let range = w.range?;
    let r = layout.rect(id)?;
    let [left_pad, right_pad] = [w.padding[3], w.padding[1]].map(|v| px(8 + i64::from(v)));
    let left = i64::from(r.x.raw()) + left_pad;
    let width = i64::from(r.w.raw()) - left_pad - right_pad;
    if width <= 0 {
        return None;
    }
    let x = (i64::from(p.x.raw()) - left).clamp(0, width);
    let (min, max) = (i64::from(range.min.raw()), i64::from(range.max.raw()));
    let v = (min + x * (max - min) / width).clamp(i64::from(i32::MIN), i64::from(i32::MAX));
    match tree.check(UiAction::Set(id, v as i32)).ok()? {
        UiAction::Set(_, v) => Some(v),
        _ => None,
    }
}
