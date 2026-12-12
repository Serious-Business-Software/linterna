//! Headless screenshots of any game: render a session's current state to an image or a PNG file with no window,
//! through the composer the window draws with: the game's draw list and render plan (cameras, targets, post passes
//! and materials, with its shaders), background and ambient light. Games reach it as `linterna::screenshot` from
//! their own tests and examples; bug reports and `linterna game-capture` use it too.

use game::Game;
use game::platform::Platform;
use game::render::Quality;
use game::session::Session;
use render::capture::{Capturer, describe_plan};
use render::compose::GameFrame;
use std::path::Path;

pub use render::readback::RgbaImage;

/// The window's starting size and the virtual screen's size, in pixels.
pub const SIZE: [u32; 2] = [1280, 720];

/// The size a capture of a game with `screen` takes when none is given (F9 reports, `game-capture`): [`SIZE`] for
/// the landscape screen, the screen's own size for any other (E5 rule 14).
pub fn size_for(screen: game::Screen) -> [u32; 2] {
    match screen == game::Screen::LANDSCAPE {
        true => SIZE,
        false => screen.size.map(u32::from),
    }
}

/// The draw context a capture of `G` at `size` draws with on `platform`: the screen's view at that size.
fn capture_ctx<G: Game>(size: [u32; 2], platform: Platform) -> game::progress::DrawCtx<'static> {
    let setup = game::ScreenSetup {
        screen: G::SCREEN,
        ..game::ScreenSetup::default()
    };
    game::progress::DrawCtx {
        platform,
        screen: Some(setup.place(size).view),
        ..game::progress::DrawCtx::plain()
    }
}

/// A headless GPU kept open for any number of screenshots. Opening one takes a moment, so a test or example that
/// takes several shots should keep one. It is rebuilt only when a game with its own shaders follows another game.
pub struct Screenshots {
    capturer: Capturer,
    quality: Option<Quality>,
    /// The game whose shaders the composer holds, or `None` for none.
    shaders_of: Option<&'static str>,
}

impl Screenshots {
    /// Opens a headless GPU drawing at the `Full` quality tier, for any game. Fails with the reason when the
    /// machine has none.
    pub fn new() -> anyhow::Result<Screenshots> {
        Ok(Screenshots {
            capturer: Capturer::with_shaders(&[], None)?,
            quality: None,
            shaders_of: None,
        })
    }

    /// Opens a headless GPU with `G`'s shaders already built, at a quality tier (`Full` when `None`), as a window
    /// at that tier draws.
    pub fn for_game<G: Game>(quality: Option<Quality>) -> anyhow::Result<Screenshots> {
        Ok(Screenshots {
            capturer: Capturer::with_shaders(G::shaders(), quality)?,
            quality,
            shaders_of: (!G::shaders().is_empty()).then(std::any::type_name::<G>),
        })
    }

    /// Draws `session`'s current state at `size` (width and height in pixels) and returns the pixels. The world
    /// is framed by the game's `view` (or its plan's cameras) at the image's aspect, and screen-space items by the
    /// game's virtual screen (`Game::SCREEN`) placed in the image, as in a window of that size.
    pub fn image<G: Game>(
        &mut self,
        session: &Session<G>,
        size: [u32; 2],
    ) -> anyhow::Result<RgbaImage> {
        Ok(self.described(session, size)?.0)
    }

    /// `image`, drawn for `platform` through `Game::draw_with` as a runner on that device draws, such as
    /// [`Platform::touch_screen`] for a phone's "Tap" prompts. `platform` changes only what is drawn.
    pub fn image_on<G: Game>(
        &mut self,
        session: &Session<G>,
        size: [u32; 2],
        platform: &Platform,
    ) -> anyhow::Result<RgbaImage> {
        let ctx = capture_ctx::<G>(size, *platform);
        let draw = |state: &G::State, list: &mut game::DrawList| G::draw_with(state, &ctx, list);
        Ok(self.drawn_with(session, size, draw)?.0)
    }

    /// `image`, with a description of the game's render plan and what drawing it reported (warnings and
    /// fallbacks) when the plan is not the default.
    pub fn described<G: Game>(
        &mut self,
        session: &Session<G>,
        size: [u32; 2],
    ) -> anyhow::Result<(RgbaImage, Option<String>)> {
        let ctx = capture_ctx::<G>(size, Platform::default());
        self.drawn_with(
            session,
            size,
            |state: &G::State, list: &mut game::DrawList| G::draw_with(state, &ctx, list),
        )
    }

    /// Draws `session`'s current state with `draw` filling the draw list.
    fn drawn_with<G: Game>(
        &mut self,
        session: &Session<G>,
        size: [u32; 2],
        draw: impl FnOnce(&G::State, &mut game::DrawList),
    ) -> anyhow::Result<(RgbaImage, Option<String>)> {
        let game = std::any::type_name::<G>();
        let wanted = (!G::shaders().is_empty()).then_some(game);
        if wanted != self.shaders_of {
            self.capturer = Capturer::with_shaders(G::shaders(), self.quality)?;
            self.shaders_of = wanted;
        }
        let state = session.state();
        let mut list = game::DrawList::default();
        draw(state, &mut list);
        // The widgets as every capture draws them: settled, with the default theme (UI contract, Fixed rule 17).
        ui::draw_capture_on(
            &game::UiTree::of::<G>(state),
            &G::view(state),
            G::SCREEN,
            &mut list,
        );
        let mut plan = game::RenderPlan::default();
        G::render(state, &mut plan);
        let (view, background, ambient) = (G::view(state), G::background(state), G::ambient(state));
        let tick = session.tick_index();
        let frame = GameFrame::still(&list, &plan, view, background, ambient, tick, G::TICK_RATE);
        self.capturer.set_screen(game::ScreenSetup {
            screen: G::SCREEN,
            ..game::ScreenSetup::default()
        });
        let (image, report) = self.capturer.capture_frame(&frame, size)?;
        let described = (!plan.is_default()).then(|| describe_plan(&plan, &report));
        Ok((image, described))
    }

    /// Draws `session`'s current state at `size` and writes it to `path` as a PNG, creating its folder.
    pub fn save_png<G: Game>(
        &mut self,
        session: &Session<G>,
        size: [u32; 2],
        path: &Path,
    ) -> anyhow::Result<()> {
        self.image(session, size)?.write_png(path)
    }
}

/// Opens a headless GPU, draws `session`'s current state at `size` and writes it to `path` as a PNG. For more
/// than one shot, keep a [`Screenshots`].
pub fn save_png<G: Game>(session: &Session<G>, size: [u32; 2], path: &Path) -> anyhow::Result<()> {
    Screenshots::new()?.save_png(session, size, path)
}
