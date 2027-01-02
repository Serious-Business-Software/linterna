//! The render plans a runner keeps beside its two draw lists.

use game::d3::DrawList3d;
use game::{DrawList, Game, RenderPlan};
use render::compose::GameFrame;

static EMPTY_3D: DrawList3d = DrawList3d::EMPTY;

/// The previous and the current tick's render plans, kept exactly as a runner keeps its `prev` and `curr` draw
/// lists (render contract, Fixed rule 1), so the renderer can pair a target's own list across ticks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plans {
    pub prev: RenderPlan,
    pub curr: RenderPlan,
}

impl Plans {
    /// Both plans from `state`, as at the start of a run or after a restart.
    pub fn new<G: Game>(state: &G::State) -> Plans {
        let mut curr = RenderPlan::default();
        G::render(state, &mut curr);
        Plans {
            prev: curr.clone(),
            curr,
        }
    }

    /// The frame a runner draws for `state` after tick `tick`: `prev` and `curr` with the two plans, the game's
    /// view, background and ambient light, at interpolation fraction `alpha`.
    pub fn frame<'a, G: Game>(
        &'a self,
        state: &G::State,
        lists: [&'a DrawList; 2],
        tick: u32,
        alpha: f32,
    ) -> GameFrame<'a> {
        let (view, background, ambient) = (G::view(state), G::background(state), G::ambient(state));
        GameFrame {
            prev: lists[0],
            curr: lists[1],
            prev_3d: &EMPTY_3D,
            curr_3d: &EMPTY_3D,
            prev_plan: &self.prev,
            plan: &self.curr,
            view,
            background,
            ambient,
            tick,
            tick_rate: G::TICK_RATE,
            alpha,
            videos: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn frame_3d<'a, G: Game>(
        &'a self,
        state: &G::State,
        lists: [&'a DrawList; 2],
        lists_3d: [&'a DrawList3d; 2],
        tick: u32,
        alpha: f32,
    ) -> GameFrame<'a> {
        let mut f = self.frame::<G>(state, lists, tick, alpha);
        (f.prev_3d, f.curr_3d) = (lists_3d[0], lists_3d[1]);
        f
    }

    /// After a tick: the current plan becomes the previous one and the current one is rebuilt from `state` on a
    /// cleared plan.
    pub fn advance<G: Game>(&mut self, state: &G::State) {
        std::mem::swap(&mut self.prev, &mut self.curr);
        self.curr.clear();
        G::render(state, &mut self.curr);
    }
}

/// Plays event batches using the same listener as the frame being drawn.
#[cfg(feature = "audio")]
pub fn play_frame_audio<'a, B: audio::AudioBackend>(
    player: &mut audio::AudioPlayer<B>,
    frame: &GameFrame<'_>,
    size: [u32; 2],
    batches: impl IntoIterator<
        Item = (
            &'a [game::Event],
            &'a game::EventPositions,
            &'a game::EventPositions3d,
        ),
    >,
) {
    let mut batches = batches
        .into_iter()
        .filter(|(events, _, _)| !events.is_empty())
        .peekable();
    if batches.peek().is_none() {
        return;
    }
    let listener = render::plan::listener_camera(frame.plan, &frame.view, size);
    let listener_3d = frame
        .curr_3d
        .cameras()
        .last()
        .map(|c| (c.eye, c.orientation));
    for (events, positions, positions_3d) in batches {
        player.handle_events_at_3d(
            events,
            positions,
            positions_3d,
            listener.center,
            listener.half_extent_units[0],
            listener_3d,
        );
    }
}
