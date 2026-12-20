//! Placing root panels (Fixed rule 9): against the virtual screen, the safe area, or a world point projected
//! through the camera's view (Clarifications) and then moved the least distance into the safe area.

use super::flow::{Ctx, along, floor_px, parts, px};
use game::widget::{Frame, Place};

impl Ctx<'_> {
    /// The game's screen in raw units (`env.screen`).
    fn screen(&self) -> [i64; 2] {
        self.env.screen.size.map(|v| px(i32::from(v)))
    }

    /// The safe area: the virtual screen inset by the environment's safe-area insets.
    pub fn safe_rect(&self) -> [i64; 4] {
        let s = self.env.safe_area;
        let (left, top) = (px(s.left), px(s.top));
        let [sw, sh] = self.screen();
        let w = (sw - left - px(s.right)).max(0);
        let h = (sh - top - px(s.bottom)).max(0);
        [left, top, w, h]
    }

    /// Where a world point lands on the virtual screen through the camera, floored to whole pixels.
    fn project(&self, at: game::WorldPos) -> Option<[i64; 2]> {
        let view = self.camera?;
        let hh = i64::from(view.half_height.0);
        if hh <= 0 {
            return None;
        }
        let d = view.center.delta_to(at);
        let [sw, sh] = self.screen();
        let half = [sw / 2, sh / 2];
        let fh = i64::from(self.env.screen.size[1]);
        let scale = |v: i32| (i64::from(v) * fh * super::PX).div_euclid(2 * hh);
        Some([
            floor_px(half[0] + scale(d.x.0)),
            floor_px(half[1] - scale(d.y.0)),
        ])
    }

    pub fn root(&mut self, i: usize) {
        self.place_node(i);
    }

    pub(crate) fn place_node(&mut self, i: usize) {
        let outer = self.clip;
        self.clip = None;
        let [sw, sh] = self.screen();
        let screen = [0, 0, sw, sh];
        let place = self
            .widget(i)
            .place
            .unwrap_or(Place::screen(Default::default()));
        let (frame, world) = match place.frame {
            Frame::Screen => (screen, false),
            Frame::Safe => (self.safe_rect(), false),
            Frame::World(at) => match self.project(at) {
                Some([x, y]) => ([x, y, 0, 0], true),
                None => {
                    self.unprojected[i] = true;
                    (screen, false)
                }
            },
        };
        // A world point has no size: sizes and percents are of the screen.
        let basis = if world { screen } else { frame };
        let fit = self.measure(i, basis[2]);
        let size = [0, 1].map(|a| self.rule(i, a, fit[a], Some(basis[2 + a])));
        let p = parts(place.anchor);
        let mut at = [0, 1].map(|a| {
            let start = frame[a] + along(frame[2 + a], p[a]) - along(size[a], p[a]);
            start + px(place.offset[a])
        });
        if world {
            let safe = self.safe_rect();
            for a in 0..2 {
                let far = safe[a] + safe[2 + a] - size[a];
                at[a] = at[a].min(far).max(safe[a]);
            }
        }
        self.arrange(i, [at[0], at[1], size[0], size[1]]);
        self.clip = outer;
    }
}
