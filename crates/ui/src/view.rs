//! Host-owned presentation, keyed by widget id, never serialized into state: hover, the pressed widget, scroll
//! offsets, the drag ghost, the edit buffer, the tooltip and the appear and disappear tweens. Layout reads only the
//! scroll offsets.

use crate::{APPEAR, DISAPPEAR, Layout, UiEnv};
use fixed::{Fx, Vec2Fx};
use game::WidgetId;
use game::widget::{Role, UiTree};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// A tree and its layout as the resolver saw them, kept to draw roots that leave it.
pub(crate) type Snapshot = Arc<(UiTree, Layout)>;

/// A root fading out of the tree: the snapshot it is drawn from, its index there and when it left.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Leaving {
    pub snap: Snapshot,
    pub root: usize,
    pub start: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UiView {
    scroll: BTreeMap<WidgetId, [Fx; 2]>,
    pub(crate) tooltip: Option<WidgetId>,
    pub(crate) drag: Option<(WidgetId, Vec2Fx)>,
    pub(crate) edit: Option<(WidgetId, String, String)>,
    pub(crate) hover: Option<WidgetId>,
    pub(crate) pressed: Option<WidgetId>,
    /// The focus the scroll offsets were last moved to show.
    pub(crate) revealed: Option<WidgetId>,
    /// Presentation time in milliseconds, from `advance`.
    clock: u64,
    /// The named widgets of the tree last advanced.
    seen: BTreeSet<WidgetId>,
    /// When each appearing widget entered the tree.
    appear: BTreeMap<WidgetId, u64>,
    pub(crate) leaving: Vec<Leaving>,
    /// The tree the resolver saw first after the last `advance`, and whether it has been taken since.
    last: Option<Snapshot>,
    taken: bool,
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

    /// Moves presentation time on by `dt_ms` of the host's frame clock and compares `tree` with the tree last
    /// advanced: each widget that entered starts an appear tween (the outermost only, so a new screen tweens once),
    /// and each root that left starts a disappear tween, drawn from the tree the resolver last saw. Reduce motion
    /// ends every tween at once and starts none. Finished tweens are dropped.
    pub fn advance(&mut self, tree: &UiTree, dt_ms: u32, env: &UiEnv) {
        self.clock += u64::from(dt_ms);
        self.taken = false;
        // Only membership changes start tweens. Compare the two sorted
        // indexes exactly, including when a widget was replaced in place.
        let unchanged = self.seen.len() == tree.widget_ids().len()
            && self.seen.iter().copied().eq(tree.widget_ids());
        if env.reduce_motion {
            (self.appear, self.leaving, self.last) = Default::default();
            if !unchanged {
                self.seen = tree.widget_ids().collect();
            }
            return;
        }
        if !unchanged {
            self.membership_changed(tree);
        }
        let clock = self.clock;
        self.appear.retain(|_, &mut s| !APPEAR.done(clock - s));
        self.leaving.retain(|l| !DISAPPEAR.done(clock - l.start));
    }

    fn membership_changed(&mut self, tree: &UiTree) {
        let widgets = tree.widgets();
        let now: BTreeSet<WidgetId> = tree.widget_ids().collect();
        let new = |id: Option<WidgetId>| id.filter(|id| !self.seen.contains(id));
        let entered: Vec<WidgetId> = widgets
            .iter()
            .filter_map(|w| {
                let id = new(w.id)?;
                let mut up = w.parent;
                while let Some(p) = up {
                    if new(widgets[p].id).is_some() {
                        return None;
                    }
                    up = widgets[p].parent;
                }
                Some(id)
            })
            .collect();
        for id in entered {
            self.appear.insert(id, self.clock);
        }
        if let Some(snap) = self.last.clone() {
            for (root, w) in snap.0.widgets().iter().enumerate() {
                let gone =
                    w.id.filter(|id| self.seen.contains(id) && !now.contains(id));
                if let (None, Some(_)) = (w.parent, gone) {
                    let (snap, start) = (snap.clone(), self.clock);
                    self.leaving.push(Leaving { snap, root, start });
                }
            }
        }
        self.seen = now;
    }

    /// Whether the last tree advanced was empty and nothing is leaving, so advancing an empty tree changes nothing.
    pub(crate) fn idle(&self) -> bool {
        self.seen.is_empty() && self.leaving.is_empty()
    }

    /// How far widget `id`'s appear tween has come, eased; `None` when it is not appearing.
    pub fn appearing(&self, id: WidgetId) -> Option<f32> {
        let start = self.appear.get(&id)?;
        Some(APPEAR.at(self.clock - start))
    }

    /// The roots leaving the tree, oldest first, with how far each disappear tween has come, eased.
    pub fn disappearing(&self) -> Vec<(WidgetId, f32)> {
        self.leaving
            .iter()
            .filter_map(|l| {
                let id = l.snap.0.widgets()[l.root].id?;
                Some((id, DISAPPEAR.at(self.clock - l.start)))
            })
            .collect()
    }

    /// How far down, in virtual pixels, and how opaque the leaving root `l` draws.
    pub(crate) fn leaving_motion(&self, l: &Leaving) -> (f32, f32) {
        let p = DISAPPEAR.at(self.clock - l.start);
        (p * crate::SLIDE, 1.0 - p)
    }

    /// The resolver's tree and layout, kept once per frame (and only when they changed) for roots that leave.
    pub(crate) fn saw(&mut self, tree: &UiTree, layout: &Layout, env: &UiEnv) {
        if self.taken || env.reduce_motion {
            return;
        }
        self.taken = true;
        if self
            .last
            .as_ref()
            .is_none_or(|s| s.0 != *tree || s.1 != *layout)
        {
            self.last = Some(Arc::new((tree.clone(), layout.clone())));
        }
    }

    /// What captures draw (Fixed rule 18): no hover or press, every tween at its end and nothing leaving, no drag
    /// ghost, tooltip or edit buffer, and each scroll offset the nearest to 0 that shows the tree's focus whole
    /// (else 0), found on `layout` (the tree laid out with this view). Lay the tree out again with the settled view
    /// before drawing it, so a capture is a pure function of the state, the environment, the theme and the size.
    pub fn settled(&self, tree: &UiTree, layout: &Layout) -> UiView {
        let mut out = UiView::new();
        if let Some(focus) = tree.focus() {
            for (id, axis, offset) in reveal(tree, layout, focus, |_| 0) {
                out.scroll_to(id, axis, offset);
            }
        }
        out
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
    reveal_index(tree, layout, i, base)
}

/// Same as [`reveal`] for a widget index; placed `Role::Element` nodes never scroll ancestor containers.
pub(crate) fn reveal_index(
    tree: &UiTree,
    layout: &Layout,
    i: usize,
    base: impl Fn(WidgetId) -> i64,
) -> Vec<(WidgetId, usize, i64)> {
    let widgets = tree.widgets();
    if widgets
        .get(i)
        .is_none_or(|w| w.role == Role::Element && w.place.is_some())
    {
        return Vec::new();
    }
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
