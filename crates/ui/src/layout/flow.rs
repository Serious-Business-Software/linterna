//! Measure and arrange (Fixed rule 8), in raw `Fx` units held in `i64`.

use super::{PX, SCREEN};
use crate::{Theme, UiEnv, UiWarning, WidgetState};
use game::widget::{Anchor, Role, Size, UiTree, Widget};

pub(crate) struct Ctx<'a> {
    pub tree: &'a UiTree,
    pub theme: &'a Theme,
    pub env: &'a UiEnv,
    /// Each widget's arranged rectangle, `[x, y, w, h]`, whole pixels.
    pub rects: Vec<[i64; 4]>,
    pub warnings: Vec<UiWarning>,
}

pub(crate) fn px(n: impl Into<i64>) -> i64 {
    n.into() * PX
}

fn floor_px(v: i64) -> i64 {
    v.div_euclid(PX) * PX
}

/// Where along a free `space` an anchor puts its start: 0, half (floored) or all.
pub(crate) fn along(space: i64, part: u8) -> i64 {
    match part {
        0 => 0,
        1 => floor_px(space.div_euclid(2)),
        _ => space,
    }
}

/// An anchor's horizontal and vertical parts: 0 start, 1 middle, 2 end.
pub(crate) fn parts(a: Anchor) -> [u8; 2] {
    use Anchor::*;
    match a {
        TopLeft => [0, 0],
        Top => [1, 0],
        TopRight => [2, 0],
        Left => [0, 1],
        Center => [1, 1],
        Right => [2, 1],
        BottomLeft => [0, 2],
        Bottom => [1, 2],
        BottomRight => [2, 2],
    }
}

fn is_leaf(role: Role) -> bool {
    use Role::*;
    !matches!(
        role,
        Screen | Modal | Row | Column | Grid | Stack | Scroll | List
    )
}

impl Ctx<'_> {
    pub fn widget(&self, i: usize) -> &Widget {
        &self.tree.widgets()[i]
    }

    /// The widget's padding, top, right, bottom, left: its own, plus the theme's for leaf controls.
    pub fn padding(&self, i: usize) -> [i64; 4] {
        let w = self.widget(i);
        let theme = if is_leaf(w.role) {
            let state = WidgetState::Normal;
            self.theme
                .style(w.role, w.class, state, self.env.contrast)
                .padding
        } else {
            [0; 4]
        };
        [0, 1, 2, 3].map(|k| px(w.padding[k]) + px(theme[k]))
    }

    /// The smallest size the theme gives a role (Clarifications), in raw units.
    fn theme_min(role: Role) -> [i64; 2] {
        match role {
            Role::Button => [px(96), px(48)],
            Role::Toggle | Role::Slider | Role::Tabs | Role::TextField => [0, px(48)],
            _ => [0, 0],
        }
    }

    /// `v` held between the widget's minimum (and the theme's) and its maximum on `axis`.
    pub fn clamp(&self, i: usize, axis: usize, v: i64) -> i64 {
        let w = self.widget(i);
        let min = px(w.min[axis]).max(Ctx::theme_min(w.role)[axis]);
        v.min(px(w.max[axis])).max(min)
    }

    /// The size rule on `axis` against a parent content length, clamped; fill and fit give `fit`.
    pub fn rule(&self, i: usize, axis: usize, fit: i64, parent: Option<i64>) -> i64 {
        let w = self.widget(i);
        let v = match ([w.width, w.height][axis], parent) {
            (Size::Px(n), _) => px(n),
            (Size::Percent(p), Some(c)) => (c * i64::from(p)).div_euclid(100),
            _ => fit,
        };
        self.clamp(i, axis, v)
    }

    pub fn root(&mut self, i: usize) {
        let frame = [0, 0, px(SCREEN[0]), px(SCREEN[1])];
        let fit = self.measure(i, frame[2]);
        let size = [0, 1].map(|a| self.rule(i, a, fit[a], Some(frame[2 + a])));
        let place = self
            .widget(i)
            .place
            .unwrap_or(game::widget::Place::screen(Anchor::TopLeft));
        let (p, offset) = (parts(place.anchor), place.offset);
        let at = [0, 1].map(|a| {
            let start = frame[a] + along(frame[2 + a], p[a]) - along(size[a], p[a]);
            start + px(offset[a])
        });
        self.arrange(i, [at[0], at[1], size[0], size[1]]);
    }

    /// The widget's outer fit size: its padding for now; children come with rows and columns.
    pub fn measure(&mut self, i: usize, limit: i64) -> [i64; 2] {
        let pad = self.padding(i);
        let fit = [pad[1] + pad[3], pad[0] + pad[2]];
        [
            self.rule(i, 0, fit[0], Some(limit)),
            self.rule(i, 1, fit[1], None),
        ]
    }

    /// Gives the widget `r`, its edges floored to whole pixels.
    pub fn arrange(&mut self, i: usize, r: [i64; 4]) {
        let (x0, y0) = (floor_px(r[0]), floor_px(r[1]));
        let (x1, y1) = (floor_px(r[0] + r[2]), floor_px(r[1] + r[3]));
        self.rects[i] = [x0, y0, x1 - x0, y1 - y0];
    }
}
