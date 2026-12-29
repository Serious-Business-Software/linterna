//! Headless screenshots of any game: render a session's current state to an image or a PNG file with no window,
//! through the composer the window draws with: the game's draw list and render plan (cameras, targets, post passes
//! and materials, with its shaders), background and ambient light. Games reach it as `linterna::screenshot` from
//! their own tests and examples; bug reports and `linterna game-capture` use it too. A game with `Game::ONE_BIT` is
//! taken as its handheld shows it ([`crate::one_bit`]), whatever the device asked for.

use crate::video::{VideoCache, VideoStore};
use anyhow::Context;
use game::Game;
use game::platform::Platform;
use game::render::Quality;
use game::session::Session;
use game::video::VideoSet;
use render::capture::{Capturer, describe_plan, describe_with};
use render::compose::GameFrame;
use std::path::{Path, PathBuf};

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

/// The draw context a capture with `setup` at `size` draws with on `platform`: the screen's view at that size.
fn capture_ctx(
    setup: game::ScreenSetup,
    size: [u32; 2],
    fold: Option<([i32; 4], bool)>,
    platform: Platform,
    tick: u32,
) -> game::progress::DrawCtx<'static> {
    let window = setup.window(size, fold);
    game::progress::DrawCtx {
        platform,
        screen: Some(setup.place(size).view),
        window: Some(window),
        tick,
        shapes_3d: render::SHAPES_3D,
        ..game::progress::DrawCtx::plain()
    }
}

/// What a game's captures need besides its state: `linterna::Play` fills it from its own settings, and `None` or a
/// folder of clips turns into one.
#[derive(Clone, Copy, Default)]
pub struct Look<'a> {
    /// Clips read before the default folders ([`Screenshots::video_dir`]).
    pub videos: Option<&'a Path>,
    /// The theme and strings of the game's widgets ([`Screenshots::set_ui`]).
    pub ui: Option<&'a ui::Host>,
}

impl<'a> From<Option<&'a Path>> for Look<'a> {
    fn from(videos: Option<&'a Path>) -> Look<'a> {
        Look { videos, ui: None }
    }
}

/// A headless GPU kept open for any number of screenshots. Opening one takes a moment, so a test or example that
/// takes several shots should keep one. It is rebuilt only when a game with its own shaders follows another game.
pub struct Screenshots {
    /// `None` until a game needs it: a one-bit picture is drawn without a GPU.
    capturer: Option<Capturer>,
    quality: Option<Quality>,
    /// The game whose shaders the composer holds, or `None` for none.
    shaders_of: Option<&'static str>,
    /// The device's insets in drawable pixels (left, top, right, bottom) and whether it is a phone.
    device: ([u32; 4], bool),
    /// The device's fold strip in drawable pixels and whether it is bent.
    fold: Option<([i32; 4], bool)>,
    /// The videos folder `video_dir` set.
    videos_dir: Option<PathBuf>,
    /// The frame cache and the set it serves.
    videos: Option<(&'static VideoSet, VideoCache)>,
    /// What draws the widgets, or `None` for the default theme and no strings.
    ui: Option<ui::Host>,
}

impl Screenshots {
    /// Opens a headless GPU drawing at the `Full` quality tier, for any game. Fails with the reason when the
    /// machine has none.
    pub fn new() -> anyhow::Result<Screenshots> {
        Ok(Screenshots {
            capturer: Some(Capturer::with_shaders(&[], None)?),
            quality: None,
            shaders_of: None,
            device: ([0; 4], false),
            fold: None,
            videos_dir: None,
            videos: None,
            ui: None,
        })
    }

    /// Opens a headless GPU (none for a one-bit game) with `G`'s shaders already built, at a quality tier (`Full` when `None`), as a window
    /// at that tier draws.
    pub fn for_game<G: Game>(quality: Option<Quality>) -> anyhow::Result<Screenshots> {
        let gpu = || Capturer::with_shaders(G::shaders(), quality);
        Ok(Screenshots {
            capturer: G::ONE_BIT.is_none().then(gpu).transpose()?,
            quality,
            shaders_of: (!G::shaders().is_empty()).then(std::any::type_name::<G>),
            device: ([0; 4], false),
            fold: None,
            videos_dir: None,
            videos: None,
            ui: None,
        })
    }

    /// Captures from now on as on a device with `insets` (drawable pixels: left, top, right, bottom) that is a
    /// `phone` or not, as its runner places the game's screen (E5 rules 2 and 8): a portrait frame sits above a
    /// phone's home indicator, and the draw context's view and safe area follow. Zero and `false` by default.
    pub fn set_device(&mut self, insets: [u32; 4], phone: bool) {
        self.device = (insets, phone);
    }

    /// Captures from now on as on a folding phone whose fold is `strip` (drawable pixels: left, top, right, bottom),
    /// `bent` or lying flat, so `DrawCtx::window_view` has a fold. `None`, the default, is a screen that does not
    /// fold. The strip must run right across the captured size, as on a phone.
    pub fn set_fold(&mut self, fold: Option<([i32; 4], bool)>) {
        self.fold = fold;
    }

    /// Loads clips from `path` before the default videos folders (`LINTERNA_VIDEO_DIR`, the packaged `videos`
    /// folder, `videos/` in the current folder). Decoded frames are kept between captures of one game.
    pub fn video_dir(&mut self, path: impl Into<PathBuf>) {
        self.videos_dir = Some(path.into());
        self.videos = None;
    }

    /// Draws the game's widgets from now on with this host's theme, strings and settings, such as
    /// `linterna::play::<MyGame>(config).ui_theme("ui-theme.json").ui_host()`. Without one a capture has the default theme
    /// and no strings.
    pub fn set_ui(&mut self, host: ui::Host) {
        self.ui = Some(host);
    }

    /// Takes the clips folder and the widgets' look that `look` has.
    pub(crate) fn dress(&mut self, look: Look<'_>) {
        if let Some(videos) = look.videos {
            self.video_dir(videos);
        }
        if let Some(ui) = look.ui {
            self.set_ui(ui.for_captures());
        }
    }

    /// The frame cache for `set`, kept while the set and the folder stay the same.
    fn cache(&mut self, set: &'static VideoSet) -> VideoCache {
        match &self.videos {
            Some((held, cache)) if std::ptr::eq(*held, set) => cache.clone(),
            _ => {
                let mut store = VideoStore::new();
                if let Some(dir) = &self.videos_dir {
                    store.set_dir(dir);
                }
                let cache = VideoCache::new(store, set);
                self.videos = Some((set, cache.clone()));
                cache
            }
        }
    }

    /// The placement setup for `G` on this capturer's device.
    fn setup<G: Game>(&self) -> game::ScreenSetup {
        let (insets, phone) = self.device;
        game::ScreenSetup {
            screen: G::SCREEN,
            insets,
            phone,
        }
    }

    /// The platform a capture at `size` reports when none is given: the placed safe area, mobile on a phone.
    fn device_platform<G: Game>(&self, size: [u32; 2]) -> Platform {
        Platform {
            mobile: self.device.1,
            safe_area: self.setup::<G>().place(size).safe,
            ..Platform::default()
        }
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
        let ctx = capture_ctx(
            self.setup::<G>(),
            size,
            self.fold,
            *platform,
            session.tick_index(),
        );
        let draw = |state: &G::State, list: &mut game::DrawList| G::draw_with(state, &ctx, list);
        Ok(self.drawn_with(session, size, &ctx, draw)?.0)
    }

    /// `image`, with a description of the game's render plan and what drawing it reported (warnings and
    /// fallbacks) when the plan is not the default, and of the draw list when a video item drew nothing.
    pub fn described<G: Game>(
        &mut self,
        session: &Session<G>,
        size: [u32; 2],
    ) -> anyhow::Result<(RgbaImage, Option<String>)> {
        let ctx = capture_ctx(
            self.setup::<G>(),
            size,
            self.fold,
            self.device_platform::<G>(size),
            session.tick_index(),
        );
        self.drawn_with(
            session,
            size,
            &ctx,
            |state: &G::State, list: &mut game::DrawList| G::draw_with(state, &ctx, list),
        )
    }

    /// Draws `session`'s current state with `draw` filling the draw list.
    fn drawn_with<G: Game>(
        &mut self,
        session: &Session<G>,
        size: [u32; 2],
        ctx: &game::progress::DrawCtx<'_>,
        draw: impl FnOnce(&G::State, &mut game::DrawList),
    ) -> anyhow::Result<(RgbaImage, Option<String>)> {
        if let Some(taken) = crate::one_bit::described_at(session, size) {
            return Ok(taken);
        }
        let game = std::any::type_name::<G>();
        let wanted = (!G::shaders().is_empty()).then_some(game);
        if wanted != self.shaders_of || self.capturer.is_none() {
            self.capturer = Some(Capturer::with_shaders(G::shaders(), self.quality)?);
            self.shaders_of = wanted;
        }
        let state = session.state();
        let (mut list, mut list_3d) = (game::DrawList::default(), game::d3::DrawList3d::new());
        draw(state, &mut list);
        G::draw_3d_with(state, ctx, &mut list_3d);
        // The widgets as every capture draws them: settled (UI contract, Fixed rule 18).
        let (tree, view) = (game::UiTree::of::<G>(state), G::view(state));
        let safe = self.setup::<G>().place(size).safe.into();
        match &mut self.ui {
            Some(host) => {
                (host.env.screen, host.env.safe_area) = (G::SCREEN, safe);
                host.draw_settled(&tree, &view, &mut list)
            }
            None => ui::draw_capture_in(&tree, &view, G::SCREEN, safe, &mut list),
        };
        let mut plan = game::RenderPlan::default();
        G::render(state, &mut plan);
        let (view, background, ambient) = (G::view(state), G::background(state), G::ambient(state));
        let tick = session.tick_index();
        let videos = self.cache(G::videos());
        let frame = GameFrame::still_3d(
            &list,
            &list_3d,
            &plan,
            view,
            background,
            ambient,
            tick,
            G::TICK_RATE,
        )
        .with_videos(&videos);
        let setup = self.setup::<G>();
        let capturer = self.capturer.as_mut().context("no GPU was opened")?;
        capturer.set_screen(setup);
        let (image, report) = capturer.capture_frame(&frame, size)?;
        let draws = capturer.composer().videos();
        let mut described = (!plan.is_default()).then(|| describe_plan(&plan, &report));
        if draws.iter().any(|draw| draw.omitted.is_some()) {
            let mut text = describe_with(&list, G::videos(), draws);
            if let Some(plan) = described {
                text = text + "\n" + &plan;
            }
            described = Some(text);
        }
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
    Screenshots::for_game::<G>(None)?.save_png(session, size, path)
}
