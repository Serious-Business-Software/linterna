//! Measure and arrange for rows, columns, stacks and grids (Fixed rule 8), in raw `Fx` units held in `i64`.

use super::PX;
use super::text::TextBox;
use crate::{Strings, Theme, UiEnv, UiView, UiWarning, WidgetState};
use game::View;
use game::WidgetId;
use game::widget::{Anchor, Justify, Role, Size, UiTree, Widget};
use std::collections::BTreeMap;

pub(crate) struct Ctx<'a> {
    pub tree: &'a UiTree,
    pub theme: &'a Theme,
    pub env: &'a UiEnv,
    pub strings: &'a Strings<'a>,
    pub view: &'a UiView,
    pub camera: Option<&'a View>,
    pub kids: Vec<Vec<usize>>,
    /// Each widget's measured outer size.
    pub fit: Vec<[i64; 2]>,
    /// Each widget's arranged rectangle, `[x, y, w, h]`, whole pixels.
    pub rects: Vec<[i64; 4]>,
    /// The viewport clip of each widget inside a scroll area, and the one being arranged under.
    pub clips: Vec<Option<[i64; 4]>>,
    pub clip: Option<[i64; 4]>,
    /// Each named scroll area's content size.
    pub content: BTreeMap<WidgetId, [i64; 2]>,
    /// Each named scroll area's axis (0 across, 1 down), the offset it was laid out at and its largest offset.
    pub scrolls: BTreeMap<WidgetId, [i64; 3]>,
    /// Each text widget's laid-out text.
    pub texts: Vec<Option<TextBox>>,
    /// Whether a widget used `Frame::World` without a camera to project it.
    pub unprojected: Vec<bool>,
    pub warnings: Vec<UiWarning>,
}

pub(crate) fn is_placed_element(w: &Widget) -> bool {
    w.role == Role::Element && w.place.is_some()
}

pub(crate) fn px(n: impl Into<i64>) -> i64 {
    n.into() * PX
}

pub(crate) fn floor_px(v: i64) -> i64 {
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

fn has_text(role: Role) -> bool {
    use Role::*;
    matches!(
        role,
        Label | Rich | Button | Toggle | Slider | Tabs | TextField
    )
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

    pub(crate) fn flow_kids(&self, i: usize) -> Vec<usize> {
        self.kids[i]
            .iter()
            .copied()
            .filter(|&k| !is_placed_element(self.widget(k)))
            .collect()
    }

    /// The widget's outer fit size when `limit` is the width it may take.
    pub fn measure(&mut self, i: usize, limit: i64) -> [i64; 2] {
        let pad = self.padding(i);
        let w = self.widget(i);
        let own = match w.width {
            Size::Px(n) => px(n),
            Size::Percent(p) => (limit * i64::from(p)).div_euclid(100),
            _ => limit,
        };
        let inner = (own - pad[1] - pad[3]).max(0);
        let content = match w.role {
            Role::Row => self.measure_line(i, 0, inner),
            Role::Grid => self.measure_grid(i, inner),
            Role::Stack => self.measure_stack(i, inner),
            Role::Scroll if w.axis == game::widget::Axis::Horizontal => {
                // A strip that overflows as `arrange_scroll` judges it fits its bar below its content.
                let mut size = self.measure_line(i, 0, inner);
                let kids = self.flow_kids(i);
                let gaps = px(self.widget(i).gap) * (kids.len().max(1) as i64 - 1);
                if self.widget(i).id.is_some() && self.lengths(&kids, 0, inner) + gaps > inner {
                    size[1] += px(crate::SCROLL_BAR);
                }
                size
            }
            r if is_leaf(r) => self.leaf(i, inner),
            _ => self.measure_line(i, 1, inner),
        };
        let fit = [content[0] + pad[1] + pad[3], content[1] + pad[0] + pad[2]];
        let size = [
            self.rule(i, 0, fit[0], Some(limit)),
            self.rule(i, 1, fit[1], None),
        ];
        self.fit[i] = size;
        size
    }

    fn measure_line(&mut self, i: usize, axis: usize, inner: i64) -> [i64; 2] {
        let kids = self.flow_kids(i);
        let gap = px(self.widget(i).gap) * (kids.len().max(1) as i64 - 1);
        let mut size = [0; 2];
        size[axis] = gap;
        for k in kids {
            let s = self.measure(k, inner);
            size[axis] += s[axis];
            size[1 - axis] = size[1 - axis].max(s[1 - axis]);
        }
        size
    }

    fn measure_stack(&mut self, i: usize, inner: i64) -> [i64; 2] {
        let mut size = [0; 2];
        for k in self.flow_kids(i) {
            let s = self.measure(k, inner);
            size = [size[0].max(s[0]), size[1].max(s[1])];
        }
        size
    }

    /// The widest fit width of each column and the tallest fit height of each row.
    fn grid_tracks(&self, i: usize, kids: &[usize]) -> (Vec<i64>, Vec<i64>) {
        let c = usize::from(self.widget(i).columns.max(1));
        let mut cols = vec![0; c.min(kids.len().max(1))];
        let mut rows = vec![0; kids.len().div_ceil(c)];
        for (n, &k) in kids.iter().enumerate() {
            cols[n % c] = cols[n % c].max(self.fit[k][0]);
            rows[n / c] = rows[n / c].max(self.fit[k][1]);
        }
        (cols, rows)
    }

    fn measure_grid(&mut self, i: usize, inner: i64) -> [i64; 2] {
        let kids = self.flow_kids(i);
        for &k in &kids {
            self.measure(k, inner);
        }
        let (cols, rows) = self.grid_tracks(i, &kids);
        let gap = px(self.widget(i).gap);
        let span = |t: &[i64]| t.iter().sum::<i64>() + gap * (t.len().max(1) as i64 - 1);
        [span(&cols), span(&rows)]
    }

    /// A leaf's content size given the width it may take.
    fn leaf(&mut self, i: usize, inner: i64) -> [i64; 2] {
        let w = self.widget(i);
        match w.role {
            r if has_text(r) => self.text(i, inner),
            Role::Image => w
                .image
                .and_then(|(s, f)| s.rect(f))
                .map_or([0, 0], |r| [px(r.w), px(r.h)]),
            Role::Progress => [px(200), px(16)],
            Role::Slot => [px(64), px(64)],
            _ => [0, 0],
        }
    }

    /// Gives the widget `r` (edges floored to whole pixels) and arranges its children.
    pub fn arrange(&mut self, i: usize, r: [i64; 4]) {
        let (x0, y0) = (floor_px(r[0]), floor_px(r[1]));
        let (x1, y1) = (floor_px(r[0] + r[2]), floor_px(r[1] + r[3]));
        self.rects[i] = [x0, y0, x1 - x0, y1 - y0];
        self.clips[i] = self.clip;
        let pad = self.padding(i);
        let content = [
            x0 + pad[3],
            y0 + pad[0],
            (x1 - x0 - pad[1] - pad[3]).max(0),
            (y1 - y0 - pad[0] - pad[2]).max(0),
        ];
        let w = self.widget(i);
        match w.role {
            Role::Row => self.arrange_line(i, 0, content),
            Role::Grid => self.arrange_grid(i, content),
            Role::Stack => {
                for k in self.flow_kids(i) {
                    let cell = self.cell(i, k, content);
                    self.arrange(k, cell);
                }
            }
            Role::Scroll | Role::List => self.arrange_scroll(i, content),
            r if has_text(r) => {
                let size = self.text(i, content[2]);
                // A field's 320 is a fit width, not text: its text scrolls inside whatever width it gets.
                let wide = r != Role::TextField && size[0] > content[2];
                if wide || size[1] > content[3] {
                    self.overflow(i);
                }
            }
            r if is_leaf(r) => {}
            _ => self.arrange_line(i, 1, content),
        }
        for k in self.kids[i].clone() {
            if is_placed_element(self.widget(k)) {
                self.place_node(k);
            }
        }
    }

    /// Child `k` sized within `area` (fill takes all of it) and placed by the parent's alignment.
    fn cell(&self, parent: usize, k: usize, area: [i64; 4]) -> [i64; 4] {
        let p = parts(self.widget(parent).align);
        let mut out = area;
        for a in 0..2 {
            let fill = matches!(
                [self.widget(k).width, self.widget(k).height][a],
                Size::Fill(_)
            );
            let size = if fill {
                self.clamp(k, a, area[2 + a])
            } else {
                self.rule(k, a, self.fit[k][a], Some(area[2 + a]))
            };
            out[a] = area[a] + along(area[2 + a] - size, p[a]);
            out[2 + a] = size;
        }
        out
    }

    pub fn arrange_line(&mut self, i: usize, axis: usize, c: [i64; 4]) {
        let kids = self.flow_kids(i);
        let (gap, justify) = (px(self.widget(i).gap), self.widget(i).justify);
        let room = c[2 + axis];
        let weight = |k: usize| match [self.widget(k).width, self.widget(k).height][axis] {
            Size::Fill(w) => Some(i64::from(w.max(1))),
            _ => None,
        };
        let mut sizes: Vec<i64> = kids
            .iter()
            .map(|&k| match weight(k) {
                Some(_) => 0,
                None => self.rule(k, axis, self.fit[k][axis], Some(room)),
            })
            .collect();
        let gaps = gap * (kids.len().max(1) as i64 - 1);
        let left = (room - sizes.iter().sum::<i64>() - gaps).max(0);
        let total: i64 = kids.iter().filter_map(|&k| weight(k)).sum();
        if total > 0 {
            let mut given = 0;
            for (n, &k) in kids.iter().enumerate() {
                if let Some(wt) = weight(k) {
                    sizes[n] = left * wt / total;
                    given += sizes[n];
                }
            }
            let mut rest = left - given;
            for (n, &k) in kids.iter().enumerate() {
                if weight(k).is_some() {
                    sizes[n] += i64::from(rest > 0);
                    rest -= i64::from(rest > 0);
                    sizes[n] = self.clamp(k, axis, sizes[n]);
                }
            }
        }
        let used = sizes.iter().sum::<i64>() + gaps;
        if used > room {
            self.overflow(i);
        }
        let spare = (room - used).max(0);
        let n = kids.len() as i64;
        let mut pos = c[axis];
        for (idx, &k) in kids.iter().enumerate() {
            let shift = match justify {
                Justify::Start => 0,
                Justify::Center => along(spare, 1),
                Justify::End => spare,
                Justify::SpaceBetween if n > 1 => floor_px(spare * idx as i64 / (n - 1)),
                Justify::SpaceBetween => 0,
            };
            let mut cross = c;
            cross[axis] = pos + shift;
            cross[2 + axis] = sizes[idx];
            let mut r = self.cell(i, k, cross);
            r[axis] = pos + shift;
            r[2 + axis] = sizes[idx];
            if r[3 - axis] > c[3 - axis] {
                self.overflow(i);
            }
            self.arrange(k, r);
            pos += sizes[idx] + gap;
        }
    }

    fn arrange_grid(&mut self, i: usize, c: [i64; 4]) {
        let kids = self.flow_kids(i);
        let (mut cols, rows) = self.grid_tracks(i, &kids);
        let gap = px(self.widget(i).gap);
        let need = cols.iter().sum::<i64>() + gap * (cols.len() as i64 - 1);
        let extra = (c[2] - need).max(0);
        let n = cols.len() as i64;
        for (k, col) in cols.iter_mut().enumerate() {
            *col += extra / n + i64::from((k as i64) < extra % n);
        }
        let columns = cols.len();
        for (n, k) in kids.into_iter().enumerate() {
            let (col, row) = (n % columns, n / columns);
            let x = c[0] + cols[..col].iter().sum::<i64>() + gap * col as i64;
            let y = c[1] + rows[..row].iter().sum::<i64>() + gap * row as i64;
            let cell = self.cell(i, k, [x, y, cols[col], rows[row]]);
            self.arrange(k, cell);
        }
    }
}
