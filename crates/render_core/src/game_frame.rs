//! What a renderer is handed for one frame and what it says about it.

use crate::plan::PlanWarning;
use game::d3::DrawList3d;
use game::render::RenderPlan;
use game::{Color, DrawItem, DrawList, View};

/// Everything one frame draws: the interpolated lists and plans, the game's view, background and ambient light,
/// and the tick, tick rate and interpolation fraction the shaders read.
#[derive(Clone, Copy, Debug)]
pub struct GameFrame<'a> {
    pub prev: &'a DrawList,
    pub curr: &'a DrawList,
    pub prev_3d: &'a DrawList3d,
    pub curr_3d: &'a DrawList3d,
    pub prev_plan: &'a RenderPlan,
    pub plan: &'a RenderPlan,
    pub view: View,
    pub background: Option<Color>,
    pub ambient: u8,
    pub tick: u32,
    pub tick_rate: u32,
    pub alpha: f32,
    /// Pixels for `DrawItem::Video`; `None` draws no video items.
    pub videos: Option<&'a dyn crate::video::VideoFrames>,
}

static EMPTY_3D: DrawList3d = DrawList3d::EMPTY;

impl<'a> GameFrame<'a> {
    /// A frame at fraction 1 with prev = curr, as every capture uses.
    pub fn still(
        list: &'a DrawList,
        plan: &'a RenderPlan,
        view: View,
        background: Option<Color>,
        ambient: u8,
        tick: u32,
        tick_rate: u32,
    ) -> GameFrame<'a> {
        GameFrame {
            prev: list,
            curr: list,
            prev_3d: &EMPTY_3D,
            curr_3d: &EMPTY_3D,
            prev_plan: plan,
            plan,
            view,
            background,
            ambient,
            tick,
            tick_rate,
            alpha: 1.0,
            videos: None,
        }
    }

    /// The same frame with `frames` as its video pixel source; `still` leaves `videos` as `None`.
    pub fn with_videos(mut self, frames: &'a dyn crate::video::VideoFrames) -> GameFrame<'a> {
        self.videos = Some(frames);
        self
    }

    #[allow(clippy::too_many_arguments)]
    pub fn still_3d(
        list: &'a DrawList,
        list_3d: &'a DrawList3d,
        plan: &'a RenderPlan,
        view: View,
        background: Option<Color>,
        ambient: u8,
        tick: u32,
        tick_rate: u32,
    ) -> GameFrame<'a> {
        let mut f = Self::still(list, plan, view, background, ambient, tick, tick_rate);
        (f.prev_3d, f.curr_3d) = (list_3d, list_3d);
        f
    }

    pub fn has_3d(&self) -> bool {
        !self.prev_3d.is_empty() || !self.curr_3d.is_empty()
    }

    /// Whether the frame takes the legacy path (Fixed rule 2): a plain plan (`RenderPlan::is_plain`, at most an
    /// ambient scale), no active 3D scene, and no item in either 2D list with a material or `DrawItem::Target`.
    pub fn is_legacy(&self) -> bool {
        let plain = |l: &DrawList| {
            let new = |(i, e): (usize, &(u32, bool, DrawItem))| {
                l.material(i).is_some()
                    || matches!(e.2, DrawItem::Target { .. } | DrawItem::Video { .. })
            };
            !l.items().iter().enumerate().any(new)
        };
        !self.has_3d() && self.plan.is_plain() && plain(self.prev) && plain(self.curr)
    }
}

/// What drawing one frame reported: whether it took the legacy path (Fixed rule 2), the plan's warnings, and the
/// shaders drawn with their fallback.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FrameReport {
    pub legacy_path: bool,
    pub warnings: Vec<PlanWarning>,
    pub fallbacks: Vec<String>,
}
