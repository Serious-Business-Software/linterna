//! Scroll areas and lists: content laid out along the scroll axis at its full length, shifted by the view's
//! offset (clamped to the content and floored to a whole pixel), with every descendant clipped to the viewport.
//! An area whose content overflows reserves `SCROLL_BAR` of its content box across its axis for its bar.

use super::flow::{Ctx, floor_px, px};
use crate::SCROLL_BAR;
use game::widget::{Axis, Size};

/// The overlap of `a` and `b`, `[x, y, w, h]`; empty (zero size) when they do not meet.
pub(crate) fn intersect(a: [i64; 4], b: [i64; 4]) -> [i64; 4] {
    let (x, y) = (a[0].max(b[0]), a[1].max(b[1]));
    let x1 = (a[0] + a[2]).min(b[0] + b[2]);
    let y1 = (a[1] + a[3]).min(b[1] + b[3]);
    [x, y, (x1 - x).max(0), (y1 - y).max(0)]
}

impl Ctx<'_> {
    /// Arranges scroll area `i`'s children in its content box `c`.
    pub fn arrange_scroll(&mut self, i: usize, c: [i64; 4]) {
        let w = self.widget(i);
        let axis = usize::from(w.axis == Axis::Vertical);
        let (id, gap, room) = (w.id, px(w.gap), c[2 + axis]);
        let kids = self.kids[i].clone();
        let gaps = gap * (kids.len().max(1) as i64 - 1);
        let mut content = c;
        let mut long = self.lengths(&kids, axis, room) + gaps;
        // Single pass, no feedback: overflow is decided once, from the content measured at the full width. An
        // area that can scroll and overflows then narrows its content box by the bar and, if vertical, measures
        // its children again at that width (which can only make them longer, so it still overflows) and keeps
        // the narrower box whatever that second length is.
        if id.is_some() && long > room {
            content[3 - axis] = (c[3 - axis] - px(SCROLL_BAR)).max(0);
            if axis == 1 {
                for &k in &kids {
                    self.measure(k, content[2]);
                }
                long = self.lengths(&kids, axis, room) + gaps;
            }
        }
        let len = long.max(room);
        let wanted = id.map_or(0, |id| i64::from(self.view.scroll(id)[axis].0));
        let offset = floor_px(wanted).clamp(0, len - room);
        content[axis] -= offset;
        content[2 + axis] = len;
        if let Some(id) = id {
            self.content.insert(id, [content[2], content[3]]);
            self.scrolls.insert(id, [axis as i64, offset, len - room]);
        }
        let outer = self.clip;
        let viewport = self.rects[i];
        self.clip = Some(outer.map_or(viewport, |o| intersect(o, viewport)));
        self.arrange_line(i, axis, content);
        self.clip = outer;
    }

    /// The children's summed lengths along `axis`, fill children counting 0, gaps not included.
    pub fn lengths(&self, kids: &[usize], axis: usize, room: i64) -> i64 {
        kids.iter()
            .map(
                |&k| match [self.widget(k).width, self.widget(k).height][axis] {
                    Size::Fill(_) => 0,
                    _ => self.rule(k, axis, self.fit[k][axis], Some(room)),
                },
            )
            .sum()
    }
}
