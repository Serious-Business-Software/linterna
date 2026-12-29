//! The picture of a whole game, drawn the same way by every host: a test, a capture, a window and a handheld.

use crate::report::Kind;
use crate::{Frame, Renderer, Report, Scene};
use game::d3::{DrawList3d, Shapes3d};
use game::progress::DrawCtx;
use game::render::RenderPlan;
use game::{DrawList, Game, UiTree, WindowView};

/// What a one-bit game's [`Game::draw_with`] is told besides its state, on every host: a plain device with no saved
/// record, whose window is exactly the game's screen. A game cannot look different on a computer because of it.
pub fn draw_ctx<G: Game>(tick: u32) -> DrawCtx<'static> {
    let shown = G::SCREEN.frame_view();
    DrawCtx {
        screen: Some(shown),
        window: Some(WindowView {
            shown,
            safe: shown,
            fold: None,
        }),
        tick,
        shapes_3d: Shapes3d::Missing,
        ..DrawCtx::plain()
    }
}

/// Draws the state of one game, keeping its lists and images from one picture to the next.
pub struct Painter {
    renderer: Renderer,
    list: DrawList,
    plan: RenderPlan,
    solid: DrawList3d,
    report: Report,
}

impl Painter {
    /// A painter for `G`, or `None` for a game without [`Game::ONE_BIT`].
    pub fn new<G: Game>() -> Option<Painter> {
        Some(Painter {
            renderer: Renderer::new(G::SCREEN.size, G::ONE_BIT?),
            list: DrawList::default(),
            plan: RenderPlan::default(),
            solid: DrawList3d::default(),
            report: Report::default(),
        })
    }

    /// Draws `state` as it is after `tick` ticks.
    pub fn draw<G: Game>(&mut self, state: &G::State, tick: u32) -> &Frame {
        let ctx = draw_ctx::<G>(tick);
        self.list.clear();
        G::draw_with(state, &ctx, &mut self.list);
        self.renderer.draw(&Scene {
            list: &self.list,
            view: G::view(state),
            background: G::background(state),
        });
        self.report.clone_from(self.renderer.report());
        self.plan.clear();
        G::render(state, &mut self.plan);
        self.solid.clear();
        G::draw_3d_with(state, &ctx, &mut self.solid);
        for (kind, found) in [
            (Kind::Ambient, G::ambient(state) < 255),
            (Kind::Plan, !self.plan.is_default()),
            (Kind::Solid, !self.solid.is_empty()),
            (Kind::Widget, !UiTree::of::<G>(state).is_empty()),
        ] {
            if found {
                self.report.add(kind);
            }
        }
        self.renderer.frame()
    }

    /// The last picture.
    pub fn frame(&self) -> &Frame {
        self.renderer.frame()
    }

    /// Everything the last picture leaves out.
    pub fn report(&self) -> &Report {
        &self.report
    }

    /// The renderer, to read images and fonts ahead of time or to see how much work a picture took.
    pub fn renderer(&mut self) -> &mut Renderer {
        &mut self.renderer
    }
}
