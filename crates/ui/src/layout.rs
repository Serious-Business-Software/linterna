//! Fixed-point layout (Fixed rules 8 and 9): measure, then arrange, in whole virtual pixels on the 1280 by 720
//! virtual screen. Layout reads the tree, the theme, the environment, the strings and the presentation; it
//! never touches the simulation.

mod describe;
mod flow;
mod hit;
mod place;
mod rich;
mod scroll;
mod text;

pub use describe::describe_ui;
pub use hit::Hit;
pub(crate) use hit::{slider_at, tab_at};
pub use rich::{Run, RunKind, headless_prompt};
pub(crate) use text::width_of;
pub use text::{ELLIPSIS, TextBox};

use crate::{Strings, Theme, UiEnv, UiView, UiWarning};
use fixed::Fx;
use game::text::FontId;
use game::widget::UiTree;
use game::{View, WidgetId};
use std::collections::BTreeMap;

/// Raw `Fx` units in one virtual pixel.
pub(crate) const PX: i64 = 1 << 16;
/// The virtual screen.
pub const SCREEN: [i32; 2] = [1280, 720];

/// A rectangle in virtual pixels, top-left origin, y down. Layout's edges are whole pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UiRect {
    pub x: Fx,
    pub y: Fx,
    pub w: Fx,
    pub h: Fx,
}

impl UiRect {
    /// A rectangle from whole virtual pixels.
    pub const fn px(x: i32, y: i32, w: i32, h: i32) -> UiRect {
        UiRect {
            x: Fx(x << 16),
            y: Fx(y << 16),
            w: Fx(w << 16),
            h: Fx(h << 16),
        }
    }

    /// `[x, y, w, h]` in whole pixels, rounded down.
    pub fn to_px(self) -> [i32; 4] {
        [self.x, self.y, self.w, self.h].map(|v| v.0 >> 16)
    }

    fn raw(r: [i64; 4]) -> UiRect {
        UiRect {
            x: fx(r[0]),
            y: fx(r[1]),
            w: fx(r[2]),
            h: fx(r[3]),
        }
    }
}

fn fx(v: i64) -> Fx {
    Fx(v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32)
}

/// Every widget's rectangle, by tree index.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    rects: Vec<UiRect>,
    texts: Vec<Option<TextBox>>,
    clips: Vec<Option<UiRect>>,
    content: BTreeMap<WidgetId, [Fx; 2]>,
    scrolls: BTreeMap<WidgetId, [i64; 3]>,
    ids: BTreeMap<WidgetId, usize>,
    targets: Vec<hit::Target>,
    tab_rects: BTreeMap<WidgetId, Vec<UiRect>>,
    unprojected: Vec<bool>,
    /// The screen laid out on, which pointers must be on to hit anything; `None` (the default) is the landscape one.
    screen: Option<[u16; 2]>,
}

impl Layout {
    /// Whether `p` is on the screen this was laid out on, outside the bars (E5 rule 12).
    pub(crate) fn on_screen(&self, p: fixed::Vec2Fx) -> bool {
        let [w, h] = self
            .screen
            .unwrap_or(game::Screen::LANDSCAPE.size)
            .map(|v| i32::from(v) << 16);
        (0..w).contains(&p.x.raw()) && (0..h).contains(&p.y.raw())
    }

    pub fn rect(&self, id: WidgetId) -> Option<UiRect> {
        self.ids.get(&id).map(|&i| self.rects[i])
    }

    /// The rectangle of the widget at tree index `index`, for unnamed widgets; empty past the end.
    pub fn rect_at(&self, index: usize) -> UiRect {
        self.rects.get(index).copied().unwrap_or_default()
    }

    /// The viewport of the scroll area the widget at tree index `index` is inside (the overlap of every one it
    /// is inside), if any. Drawing clips the widget to it.
    pub fn clip(&self, index: usize) -> Option<UiRect> {
        *self.clips.get(index)?
    }

    /// The size of scroll area `scroll`'s content: at least its viewport, longer along its axis when the
    /// content is.
    pub fn content_size(&self, scroll: WidgetId) -> Option<[Fx; 2]> {
        self.content.get(&scroll).copied()
    }

    /// Scroll area `id`'s axis (0 across, 1 down), the offset it was laid out at and its largest offset, in raw
    /// units.
    pub(crate) fn scrolled(&self, id: WidgetId) -> Option<[i64; 3]> {
        self.scrolls.get(&id).copied()
    }

    /// The text the widget at tree index `index` shows, as laid out: its size and lines.
    pub fn text(&self, index: usize) -> Option<&TextBox> {
        self.texts.get(index)?.as_ref()
    }

    /// Individual tab rectangles for a `Role::Tabs` widget, in tab order.
    pub fn tab_rects(&self, id: WidgetId) -> Option<&[UiRect]> {
        self.tab_rects.get(&id).map(Vec::as_slice)
    }

    /// Whether the widget at tree index `index` used `Frame::World` without a camera to project it.
    pub fn is_unprojected(&self, index: usize) -> bool {
        self.unprojected.get(index).copied().unwrap_or(false)
    }
}

/// Lays out `tree` for `env`. `camera` is the view world-anchored panels follow (Clarifications). Returns the
/// layout and every warning: the tree's own, then layout's, in the order found. Never panics.
pub fn layout(
    tree: &UiTree,
    theme: &Theme,
    env: &UiEnv,
    strings: &Strings,
    view: &UiView,
    camera: Option<&View>,
) -> (Layout, Vec<UiWarning>) {
    let widgets = tree.widgets();
    let mut kids = vec![Vec::new(); widgets.len()];
    for (i, w) in widgets.iter().enumerate() {
        if let Some(p) = w.parent {
            kids[p].push(i);
        }
    }
    let mut ctx = flow::Ctx {
        tree,
        theme,
        env,
        strings,
        view,
        camera,
        kids,
        fit: vec![[0; 2]; widgets.len()],
        rects: vec![[0; 4]; widgets.len()],
        clips: vec![None; widgets.len()],
        clip: None,
        content: BTreeMap::new(),
        scrolls: BTreeMap::new(),
        texts: vec![None; widgets.len()],
        unprojected: vec![false; widgets.len()],
        warnings: tree
            .warnings()
            .iter()
            .map(|&w| UiWarning::Tree(w))
            .collect(),
    };
    for (i, w) in widgets.iter().enumerate() {
        if w.parent.is_none() {
            ctx.root(i);
        }
    }
    let ids = widgets
        .iter()
        .enumerate()
        .filter_map(|(i, w)| Some((w.id?, i)))
        .collect();
    let least = ctx.env.screen.touch_target;
    let targets = hit::targets(tree, &ctx.rects, &ctx.clips, least);
    let font = ctx.theme.font();
    let tab_rects = compute_tab_rects(tree, &ctx.rects, &ctx.texts, font);
    let screen = ctx.env.screen.size;
    let rects = ctx.rects.iter().map(|&r| UiRect::raw(r)).collect();
    (
        Layout {
            rects,
            texts: ctx.texts,
            clips: ctx.clips.iter().map(|c| c.map(UiRect::raw)).collect(),
            content: ctx
                .content
                .iter()
                .map(|(&id, &[w, h])| (id, [w, h].map(fx)))
                .collect(),
            scrolls: ctx.scrolls,
            ids,
            targets,
            tab_rects,
            unprojected: ctx.unprojected,
            screen: (screen != game::Screen::LANDSCAPE.size).then_some(screen),
        },
        ctx.warnings,
    )
}

fn compute_tab_rects(
    tree: &UiTree,
    rects: &[[i64; 4]],
    texts: &[Option<TextBox>],
    font_id: FontId,
) -> BTreeMap<WidgetId, Vec<UiRect>> {
    let mut out = BTreeMap::new();
    for (i, w) in tree.widgets().iter().enumerate() {
        if w.role != game::widget::Role::Tabs {
            continue;
        }
        let (Some(id), Some(tb)) = (w.id, texts[i].as_ref()) else {
            continue;
        };
        let Some(font) = font_id.chain(tb.px) else {
            continue;
        };
        let r = rects[i];
        let mut x = r[0];
        let mut list = Vec::with_capacity(tb.lines.len());
        for line in &tb.lines {
            let wide = width_of(font, line) + flow::px(40);
            list.push(UiRect::raw([x, r[1], wide, r[3]]));
            x += wide + flow::px(4);
        }
        out.insert(id, list);
    }
    out
}
