//! Linterna in one dependency.
//!
//! A game implements [`Game`](prelude::Game): a config, a state, and `init`, `tick`, `hash`, `draw` and
//! `view`. All state arithmetic uses fixed-point numbers ([`Fx`](prelude::Fx)) and all randomness comes
//! from [`TickCtx::rand`](prelude::TickCtx::rand), so the same config, seed and inputs always replay
//! the same way. [`run`] opens a window and plays it.
//!
//! The engine crates are re-exported whole for anything the prelude leaves out: [`fixed`], [`game`],
//! [`world`] (tile maps, paths, line of sight), [`physics`], [`scene`] (node trees and prefabs),
//! [`locale`] (string tables and plurals), [`nav`] (navigation meshes from tile maps, paths and steering),
//! [`ai`] (state machines, behaviour trees and utility scoring), [`ui`] (UI layout, theme and strings), and
//! with the `window` feature [`runtime`], and with the `goals` feature [`goals`] (design by goals).

#![forbid(unsafe_code)]

pub use ai;
pub use fixed;
pub use game;
pub use game::d3;
pub use locale;
pub use nav;
pub use physics;
pub use scene;
pub use schemars;
pub use serde;
pub use ui;
pub use world;

#[cfg(feature = "d3")]
pub use assets3d;
#[cfg(feature = "audio")]
pub use audio;
#[cfg(any(feature = "physics3d", feature = "nav3d"))]
pub use geom3d;
#[cfg(feature = "goals")]
pub use goals;
#[cfg(feature = "mods")]
pub use mods;
#[cfg(feature = "nav3d")]
pub use nav3d;
#[cfg(feature = "physics3d")]
pub use physics3d;
#[cfg(feature = "window")]
pub use runtime;
#[cfg(all(feature = "window", target_os = "android"))]
pub use runtime::android_native;
#[cfg(feature = "d3")]
pub use scene3d;
#[cfg(feature = "skel")]
pub use skel;
#[cfg(feature = "skel3d")]
pub use skel3d;

/// Which keys, mouse buttons and gamepad buttons drive each player's actions, for [`Play::bindings`] and
/// [`Play::bind`].
#[cfg(feature = "window")]
pub mod bindings {
    pub use runtime::bindings::{Action, ActionMap, BindingsError, InputSource};
}

/// Headless screenshots of any game from its own tests or examples, with no window and no registration:
/// `linterna::screenshot::save_png(&session, linterna::screenshot::SIZE, path)`. They draw through the window's
/// renderer with the game's background and ambient light. Keep a [`Screenshots`](screenshot::Screenshots) to take
/// several.
#[cfg(feature = "window")]
pub mod screenshot {
    pub use runtime::screenshot::{Look, RgbaImage, SIZE, Screenshots, save_png};
}

/// The picture of a game with [`Game::ONE_BIT`](game::Game::ONE_BIT), as its handheld shows it, from its own tests or
/// examples, with no window and no GPU: `linterna::one_bit::save_png(&session, path)`. A
/// [`Painter`](one_bit::Painter) keeps what it needs from one picture to the next.
#[cfg(feature = "window")]
pub mod one_bit {
    pub use game::one_bit::{OneBit, Tone};
    pub use runtime::one_bit::{Frame, Kind, Painter, Report, described, enlarge, image, save_png};
}

/// Clips from a replay (QW-2): a replay's tick range drawn headlessly as a looping animated GIF
/// ([`save_gif`](clip::save_gif)) or a PNG sequence ([`save_png_sequence`](clip::save_png_sequence)), checked against
/// the replay's hashes as it goes.
#[cfg(feature = "window")]
pub mod clip {
    pub use runtime::clip::{ClipSpec, clip_each, clip_each_in, clip_frames, clip_frames_in};
    pub use runtime::clip::{save_gif, save_png_sequence};
}

/// Video playback: the runtime's players and caches and the clip crate's types and limits.
#[cfg(feature = "window")]
pub use runtime::video;

/// How much of ground that can be dug this build shows, before anything opens, such as for choosing which modes to
/// offer. While the game runs, [`DrawCtx::shapes_3d`](game::progress::DrawCtx::shapes_3d) knows it for the device.
pub fn shapes_3d_here() -> d3::Shapes3d {
    #[cfg(feature = "window")]
    return runtime::drawing::SHAPES_3D;
    // Another runner draws, such as the web player, with the features that the game asks for.
    #[cfg(not(feature = "window"))]
    match cfg!(feature = "d3") {
        true => d3::Shapes3d::Full,
        false => d3::Shapes3d::Missing,
    }
}

pub mod repro;

/// Set to a [`ClipRequest`] as JSON, this makes [`Play::run`] write that clip and return without opening a window.
/// `cargo xtask clip <game> <replay> --to N` sets it.
#[cfg(feature = "window")]
pub const CLIP_ENV: &str = "LINTERNA_CLIP";

/// A clip [`Play::run`] writes when [`CLIP_ENV`] is set: `spec` of the replay file `replay`, into the GIF `out`, or
/// with `png` into the folder `out` as PNGs.
#[cfg(feature = "window")]
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ClipRequest {
    pub replay: std::path::PathBuf,
    pub spec: runtime::clip::ClipSpec,
    pub out: std::path::PathBuf,
    pub png: bool,
}

#[cfg(feature = "window")]
impl ClipRequest {
    /// Writes the clip for `G` and says what it wrote.
    pub fn run<G: game::Game>(&self) -> anyhow::Result<String> {
        self.run_in::<G>(None)
    }

    /// [`ClipRequest::run`] with the game's `look`: its widgets' theme and strings, and a folder of its video clips.
    pub fn run_in<'a, G: game::Game>(
        &self,
        look: impl Into<screenshot::Look<'a>>,
    ) -> anyhow::Result<String> {
        let text = std::fs::read_to_string(&self.replay)?;
        let replay = game::replay::load_game_replay(&text)?;
        if self.png {
            let files =
                runtime::clip::save_png_sequence_in::<G>(&replay, &self.spec, &self.out, look)?;
            Ok(format!(
                "wrote {} frames to {}",
                files.len(),
                self.out.display()
            ))
        } else {
            let frames = runtime::clip::save_gif_in::<G>(&replay, &self.spec, &self.out, look)?;
            Ok(format!("wrote {frames} frames to {}", self.out.display()))
        }
    }
}

/// App Store & Play Store screenshots (Q3-3): the display sizes App Store Connect and Google Play Console need
/// and the headless capture of a game's `Game::store_scenes` at them.
#[cfg(feature = "window")]
pub mod app_store {
    pub use runtime::app_store::{
        PLAY_STORE_DISPLAYS, STORE_DISPLAYS, StoreDisplay, capture, capture_in,
    };
}

/// Set to a folder, this makes [`Play::run`] write the game's App Store screenshots there and return without
/// opening a window. `cargo xtask screenshots <game> --app-store` sets it.
#[cfg(feature = "window")]
pub const APP_STORE_SCREENSHOTS_ENV: &str = "LINTERNA_APP_STORE_SCREENSHOTS";

/// Set to a folder, this makes [`Play::run`] write the game's Google Play Store screenshots there and return without
/// opening a window. `cargo xtask screenshots <game> --play-store` sets it.
#[cfg(feature = "window")]
pub const PLAY_STORE_SCREENSHOTS_ENV: &str = "LINTERNA_PLAY_STORE_SCREENSHOTS";

/// Set to a file, this makes [`Play::run`] write the game's product list there ([`store::products_json`]) and return
/// without opening a window. `cargo xtask store <game>` sets it.
#[cfg(all(feature = "window", feature = "store"))]
pub const STORE_PRODUCTS_ENV: &str = "LINTERNA_STORE_PRODUCTS";

/// Set to a file, this makes [`Play::run`] write the game's achievements and score tables there
/// ([`social::social_json`]) and return without opening a window. `cargo xtask social <game>` sets it.
#[cfg(all(feature = "window", feature = "social"))]
pub const SOCIAL_ENV: &str = "LINTERNA_SOCIAL";

/// Set to a file, this makes [`Play::run`] draw a game's speed test ([`Play::speed_test`]) offscreen on this computer, at an
/// iPhone's size, and write the report there without opening a window.
#[cfg(feature = "window")]
pub const SPEED_TEST_ENV: &str = "LINTERNA_SPEED_TEST";

/// Progress saves: a game that implements [`SaveGame`](saves::SaveGame) saves its state to named slots and loads it
/// back into a session that plays on exactly like the original run. [`Saves`](saves::Saves) keeps one game's slots in
/// a [`SaveStore`](saves::SaveStore); with the `window` feature [`on_device`](saves::on_device) keeps them in the
/// game's data folder.
pub mod saves {
    /// Cloud saves on a server that speaks the HTTP protocol in `docs/cloud-protocol.md`.
    #[cfg(feature = "cloud-http")]
    pub use cloud_http;
    /// Cloud saves for any provider: the backend trait, sync and its conflict rule, and backends.
    #[cfg(feature = "cloud")]
    pub use cloud_saves as cloud;
    pub use game::save::{
        ConflictCopy, Listed, MemoryStore, Migrating, SAVE_FORMAT, SAVE_FORMAT_VERSION, SaveError,
        SaveFile, SaveGame, SaveInfo, SaveStore, Saves, SharedStore, valid_slot,
    };
    #[cfg(feature = "window")]
    pub use runtime::saves::SaveFolder;

    /// `G`'s slots in `saves/slots` inside its data folder ([`crate::data_dir`]), or `None` where there is no such
    /// folder (the web keeps saves in the browser).
    #[cfg(feature = "window")]
    pub fn on_device<G: SaveGame>() -> Option<Saves<G, SaveFolder>> {
        SaveFolder::on_device(G::NAME).map(Saves::new)
    }
}

/// Host services: how a game reaches something outside itself, such as a store. An integration is one type that
/// implements [`Service`](services::Service), given to the window with `Play::service`; the game asks it with
/// `TickCtx::ask` and hears its answers in `Inputs::signal`.
pub mod services {
    #[cfg(any(feature = "window", feature = "store", feature = "social"))]
    pub use ::services::{Service, ServiceHost, Sheet, conformance};
    pub use game::signal::{Signal, SignalBook, SignalKind};
}

/// Selling things in a game: its products ([`Game::products`](game::Game::products)), what the player owns
/// ([`Purchases`](store::Purchases)) and the stores that `Play::store` sells through.
pub mod store {
    #[cfg(feature = "store")]
    pub use ::store::*;
    pub use game::purchases::{
        Outcome, Period, Product, ProductKind, Purchases, StoreResult, price, title,
    };

    /// `G`'s product list as JSON: each product's `id`, `title`, `about`, `kind` (`unlock`, `consumable` or
    /// `subscription`), a subscription's `group` and `period`, `test_price` and `retired`. A list that breaks the
    /// rules is an error naming the product.
    #[cfg(all(feature = "window", feature = "store"))]
    pub fn products_json<G: game::Game>() -> anyhow::Result<String> {
        game::purchases::check::<G>()?;
        let list: Vec<_> = G::products()
            .iter()
            .map(|p| {
                let (kind, group, period) = match p.kind {
                    ProductKind::Unlock => ("unlock", None, None),
                    ProductKind::Consumable => ("consumable", None, None),
                    ProductKind::Subscription { group, period } => {
                        let period = match period {
                            Period::Week => "week",
                            Period::Month => "month",
                            Period::Quarter => "quarter",
                            Period::HalfYear => "half_year",
                            Period::Year => "year",
                        };
                        ("subscription", Some(group), Some(period))
                    }
                };
                serde_json::json!({
                    "id": p.id, "title": p.title, "about": p.about, "kind": kind,
                    "group": group, "period": period, "test_price": p.test_price, "retired": p.retired,
                })
            })
            .collect();
        Ok(serde_json::to_string(&list)?)
    }

    /// The store of the device `G` runs on: the App Store in an app whose Xcode project has the `LinternaServices`
    /// framework (iPhone, iPad and Mac), and Google Play in an Android app whose project has `LinternaStore.kt`.
    /// Without them, a phone or tablet has no store, and a desktop gets the pretend store in a debug build, keeping
    /// its player in `G`'s data folder ([`crate::data_dir`]), and none in a release build.
    #[cfg(all(feature = "window", feature = "store"))]
    pub fn on_device<G: game::Game>() -> Box<dyn StoreBackend> {
        if let Some(app_store) = apple_services::app_store() {
            return Box::new(app_store);
        }
        #[cfg(target_os = "android")]
        if let Some(play) = crate::android_native::services::link("google-play") {
            return Box::new(bridge::BridgeStore::with_catalog(play));
        }
        if cfg!(any(target_os = "ios", target_os = "android")) {
            return Box::new(NoStore);
        }
        let folder = crate::data_dir(G::NAME).map(|dir| dir.join("saves"));
        pretend(folder.map(crate::saves::SaveFolder::new), G::NAME)
    }
}

/// Leaderboards, achievements and friends on the player's platform: what a game's state knows of it
/// ([`Social`](social::Social), for a game that sets [`Game::SOCIAL`](game::Game::SOCIAL)) and the platforms that
/// `Play::social` sends to.
pub mod social {
    #[cfg(feature = "social")]
    pub use ::social::*;
    pub use game::social::{
        Asked, List, Screen, Social, SocialOutcome, SocialResult, player_name, row_name, row_rank,
        row_score,
    };

    /// What `G` has for a platform's console, as JSON: whether it sets `Game::SOCIAL`, its achievements and its score
    /// tables. An id that is there twice is an error naming it.
    #[cfg(all(feature = "window", feature = "social"))]
    pub fn social_json<G: game::Game>() -> anyhow::Result<String> {
        let (achievements, tables) = (G::achievements(), G::score_tables());
        for (kind, ids) in [
            ("achievement", achievements.iter().map(|a| a.id).collect()),
            (
                "score table",
                tables.iter().map(|t| t.id).collect::<Vec<_>>(),
            ),
        ] {
            for (at, id) in ids.iter().enumerate() {
                anyhow::ensure!(!ids[..at].contains(id), "{kind} {id:?} is listed twice");
            }
        }
        let achievements: Vec<_> = achievements
            .iter()
            .map(|a| {
                serde_json::json!({
                    "id": a.id, "title": a.title, "about": a.description, "hidden": a.hidden, "target": a.target,
                })
            })
            .collect();
        let tables: Vec<_> = tables
            .iter()
            .map(|t| {
                let higher = t.better == game::progress::Better::Higher;
                serde_json::json!({ "id": t.id, "title": t.title, "higher": higher })
            })
            .collect();
        Ok(serde_json::to_string(&serde_json::json!({
            "social": G::SOCIAL, "achievements": achievements, "tables": tables,
        }))?)
    }

    /// The platform of the device `G` runs on: Game Center in an app built with it, Google Play Games in an Android app
    /// whose project has `LinternaPlayGames.kt`, the pretend one in a debug build on a desktop, and otherwise none.
    #[cfg(all(feature = "window", feature = "social"))]
    pub fn on_device<G: game::Game>() -> Box<dyn SocialBackend> {
        if let Some(game_center) = apple_services::game_center() {
            return Box::new(game_center);
        }
        #[cfg(target_os = "android")]
        if let Some(play_games) = crate::android_native::services::link("play-games") {
            return Box::new(bridge::BridgeSocial::new(play_games));
        }
        if cfg!(any(target_os = "ios", target_os = "android")) {
            return Box::new(NoSocial);
        }
        pretend(G::achievements(), G::score_tables())
    }
}

/// Slots for a game with no folder to keep purchases in. Writing fails, so the store service gives the player what
/// was bought but never finishes it, and the store delivers it again. What is earned is sent while the game runs.
#[cfg(all(any(feature = "store", feature = "social"), feature = "window"))]
struct NoFolder;

#[cfg(all(any(feature = "store", feature = "social"), feature = "window"))]
impl saves::SaveStore for NoFolder {
    fn read(&self, _: &str) -> Result<Option<String>, String> {
        Ok(None)
    }

    fn write(&mut self, _: &str, _: &str) -> Result<(), String> {
        Err("this game has no folder to keep that in".into())
    }

    fn remove(&mut self, _: &str) -> Result<bool, String> {
        Ok(false)
    }

    fn slots(&self) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }
}

/// The names nearly every game uses.
pub mod prelude {
    pub use fixed::Rng;
    pub use fixed::{Angle, Fx, QuatFx, StateHash, Vec2Fx, Vec3Fx, WorldPos, WorldPos3};
    pub use game::HashState;
    pub use game::Screen;
    pub use game::SpriteId;
    pub use game::d3::{
        Blob3, Camera3d, CellSize3, DrawItem3d, DrawList3d, Edges3, Effects3d, Emitter3d,
        Emitter3dConfig, Field3, FieldDef3, FieldEdit3, FieldError3, FieldLook3d, FieldPreview3,
        GeneratedMesh3d, LampShadows3d, Lighting3d, LookTracker, Material3d, Mesh3dId, MeshData3d,
        ModelPack, PointerMode3d, Pose3d, Primitive3d, Projection3d, RiggedMesh3d, Shape3,
        SkinWeights3d, SplatCloud3dId, SplatGloss3d, SplatLight3d, SplatPack,
    };
    pub use game::dialogue::Typewriter;
    pub use game::draw::DrawIds;
    pub use game::face::{Blink, Blinks, Eyes, Face, GazeAim};
    pub use game::haptics::{Haptic, Rumble};
    pub use game::input::{ButtonEdges, Finger};
    pub use game::motion::{Motion, Shake, Tilt};
    pub use game::platform::{InputKind, Orientation, Platform, SafeArea, SafeView, TouchMode};
    pub use game::platformer::{Jump, JumpConfig};
    pub use game::render::{
        CameraDesc, CameraId, ColorFilter, MaterialId, MaterialUse, PostPass, PostStage, Quality,
        RenderPlan, ShaderSource, TargetDesc, TargetId, TransitionShape, Viewport, WipeFrom,
    };
    pub use game::session::Session;
    pub use game::text::{DEFAULT_FONT, FontAsset, FontId};
    pub use game::touch_controls::{TouchControl, TouchControls, TouchSpot};
    pub use game::touches::{Touch, Touches};
    pub use game::transition::ScreenTransition;
    pub use game::video::{CaptionCue, ClipMeta, Playhead, VideoBus, VideoCmd, VideoId, VideoSet};
    pub use game::widget::{Anchor, Place, Size, UiEvent, t, t_args, ui_tick};
    pub use game::{
        Camera, Color, ConfigError, DrawItem, DrawList, EscapeKey, Event, Game, HitSparks, Inputs,
        OccluderShape, PlayerInput, Rgba, ScreenShake, Space, Spark, StateHasher, StoreScene,
        TickCtx, TimeScale, View, buttons,
    };
    pub use game::{UiAction, UiState, UiTree, WidgetId};
    #[cfg(feature = "goals")]
    pub use goals::{Bot, CrankIntent, Intent};

    #[cfg(feature = "audio")]
    pub use crate::Sounds;
    #[cfg(feature = "window")]
    pub use crate::{play, run};
    #[cfg(feature = "skel")]
    pub use skel::{Skeleton, SkeletonId, TrackPlay};
}

/// The folder where `app` keeps its saves and data on this device: Application Support on macOS and iOS, the XDG
/// data folder on Linux, `%APPDATA%` on Windows. `None` where there is none (the web keeps saves in the browser).
#[cfg(feature = "window")]
pub fn data_dir(app: &str) -> Option<std::path::PathBuf> {
    runtime::platform::data_dir(app)
}

/// Starts `G` from `config` and `seed` and plays it in a window until the window closes, or Escape unless the game
/// owns it (`Game::ESCAPE`).
/// The same as `linterna::play::<G>(config).seed(seed).run()`.
#[cfg(feature = "window")]
pub fn run<G: game::Game>(config: G::Config, seed: u32) -> anyhow::Result<()> {
    play::<G>(config).seed(seed).run()
}

/// Starts building a windowed game: `linterna::play::<G>(config).seed(7).sounds(sounds).run()`.
/// Use [`play_shell`] to add the built-in title and pause menus.
#[cfg(feature = "window")]
pub fn play<G: game::Game>(config: G::Config) -> Play<G> {
    Play {
        config,
        seed: 1,
        seed_set: false,
        capabilities: game::launch::Capabilities::none(),
        config_file: None,
        shader_dir: None,
        asset_dir: None,
        tools: None,
        quality: None,
        bug_reports: Some(runtime::bug_report::DEFAULT_DIR.into()),
        bindings: bindings::ActionMap::default(),
        binds: Vec::new(),
        debug_overlay: false,
        captions: false,
        screen_reader: true,
        announcements: Vec::new(),
        progress: runtime::platform::data_dir(G::NAME).map(|dir| dir.join("saves")),
        ui_theme: UiTheme::Default,
        ui_strings: None,
        ui_controls: ui::UiControls::default(),
        saves: None,
        #[cfg(feature = "cloud")]
        cloud: None,
        #[cfg(feature = "store")]
        store: None,
        #[cfg(feature = "social")]
        social: None,
        services: None,
        videos: None,
        speed_test: &[],
        #[cfg(feature = "audio")]
        sounds: None,
    }
}

/// Starts building a windowed game with the built-in title, pause and settings menus.
/// Use the usual [`Play`] options, for example `linterna::play_shell::<G>(config)?.seed(7).run()`.
///
/// The menus require [`game::Game::SCREEN`] to equal [`game::Screen::LANDSCAPE`].
/// The shell starts the wrapped game through [`game::Game::init`]. For launch contexts or
/// [`Play::saves`], use [`play`] with the game directly.
#[cfg(feature = "window")]
pub fn play_shell<G: game::Game>(config: G::Config) -> anyhow::Result<Play<game::Shell<G>>> {
    runtime::game_runner::shell_screen_check::<G>().map_err(anyhow::Error::msg)?;
    Ok(play::<game::Shell<G>>(config))
}

/// Makes the game's save hook when `run` starts, with the cloud backend if there is one.
#[cfg(feature = "window")]
type MakeHook<G> = Box<dyn FnOnce(Option<CloudBox>) -> Box<dyn runtime::game_saves::SaveHook<G>>>;
#[cfg(all(feature = "window", feature = "cloud"))]
type CloudBox = Box<dyn cloud_saves::CloudBackend>;
#[cfg(all(feature = "window", not(feature = "cloud")))]
type CloudBox = std::convert::Infallible;

/// Where a game's UI theme comes from.
#[cfg(feature = "window")]
enum UiTheme {
    Default,
    File(std::path::PathBuf),
    Embedded(&'static str),
}

/// A game ready to play in a window. Made by [`play`] or [`play_shell`].
#[cfg(feature = "window")]
pub struct Play<G: game::Game> {
    config: G::Config,
    seed: u32,
    seed_set: bool,
    capabilities: game::launch::Capabilities,
    config_file: Option<std::path::PathBuf>,
    shader_dir: Option<std::path::PathBuf>,
    asset_dir: Option<std::path::PathBuf>,
    tools: Option<std::path::PathBuf>,
    quality: Option<game::render::Quality>,
    bug_reports: Option<std::path::PathBuf>,
    bindings: bindings::ActionMap,
    binds: Vec<(usize, bindings::Action, String)>,
    debug_overlay: bool,
    captions: bool,
    screen_reader: bool,
    announcements: Vec<ui::a11y::AnnouncementSpec>,
    progress: Option<std::path::PathBuf>,
    ui_theme: UiTheme,
    ui_strings: Option<locale::Catalog>,
    ui_controls: ui::UiControls,
    saves: Option<MakeHook<G>>,
    #[cfg(feature = "cloud")]
    cloud: Option<CloudBox>,
    #[cfg(feature = "store")]
    store: Option<Box<dyn ::store::StoreBackend>>,
    #[cfg(feature = "social")]
    social: Option<Box<dyn ::social::SocialBackend>>,
    services: Option<::services::ServiceHost>,
    /// `video_dir`'s folder.
    videos: Option<std::path::PathBuf>,
    speed_test: &'static [&'static str],
    #[cfg(feature = "audio")]
    sounds: Option<Sounds>,
}

#[cfg(feature = "window")]
impl<G: game::Game> Play<G> {
    /// The seed every `TickCtx::rand` draw derives from (1 by default).
    pub fn seed(mut self, seed: u32) -> Self {
        self.seed = seed;
        self.seed_set = true;
        self
    }

    /// The device features a game with `Game::LAUNCH_CONTEXT` is told it has (`LaunchContext::capabilities`), for
    /// trying a game's motion, haptics or microphone paths on a development machine. By default none: real
    /// sensors and permissions are read once the engine supports them.
    pub fn capabilities(mut self, capabilities: game::launch::Capabilities) -> Self {
        self.capabilities = capabilities;
        self
    }

    /// The launch driver `run` gives a game with `Game::LAUNCH_CONTEXT` (`None` for any other game): its profile
    /// in the [`Play::progress_saves`] folder, [`Play::capabilities`], and a fresh seed from the device for each
    /// session unless [`Play::seed`] set one. Loading the profile happens here, and a warning is printed.
    pub fn launch_driver(
        &self,
    ) -> Option<
        runtime::launch::LaunchDriver<runtime::launch::SlotProfile, runtime::launch::DeviceClock>,
    > {
        let seeds = match self.seed_set {
            true => runtime::launch::SeedPolicy::Fixed(self.seed),
            false => runtime::launch::SeedPolicy::Entropy,
        };
        let slots = self.progress.clone().map(runtime::saves::SaveSlots::in_dir);
        runtime::launch::window_driver::<G>(slots, self.capabilities, seeds)
    }

    /// Keeps the config in this JSON file so it can be tuned while the game runs (F-89). The file is written
    /// from the config given to [`play`] if it does not exist yet; otherwise the file wins. Saving the file while
    /// the window is open restarts the game on the new values; a file that does not load is reported and play
    /// goes on.
    pub fn config_file(mut self, path: impl Into<std::path::PathBuf>) -> Self {
        self.config_file = Some(path.into());
        self
    }

    /// Reloads the game's shaders (`Game::shaders`) from `<path>/<name>.wgsl` while the game runs, when `path` is a
    /// folder. Saving a file that passes the engine's checks draws with it from the next frame; one that fails is
    /// reported, with its line and column, and the previous version keeps drawing; deleting a file goes back to the
    /// source the game embeds. While the watch is on, a material that fails draws magenta and black instead of
    /// plainly, so it is easy to spot. The simulation is never touched. Not on the web or iOS.
    pub fn shader_dir(mut self, path: impl Into<std::path::PathBuf>) -> Self {
        self.shader_dir = Some(path.into());
        self
    }

    /// Draws at this quality tier instead of the device's default (`Full` on desktop and WebGPU, `Reduced` on
    /// WebGL2 and iOS). A game's own `RenderPlan::quality` still wins.
    pub fn quality(mut self, quality: game::render::Quality) -> Self {
        self.quality = Some(quality);
        self
    }

    /// The quality tier `run` asks for, if any (see [`Play::quality`]).
    pub fn quality_tier(&self) -> Option<game::render::Quality> {
        self.quality
    }

    /// Measures a game that goes through `sections` by itself (`TickCtx::speed_section`): each section's frame, processor
    /// and GPU times, dropped frames and the device's heat, on the screen, as JSON on standard output and in
    /// `speed.json` in the game's data folder ([`data_dir`]). See `docs/speed-test.md`.
    pub fn speed_test(mut self, sections: &'static [&'static str]) -> Self {
        self.speed_test = sections;
        self
    }

    /// The shader watch `run` starts: on whenever [`Play::shader_dir`] is set and is a folder, like the config
    /// file's.
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
    pub fn shader_watch(&self) -> Option<runtime::shader_watch::ShaderWatch> {
        let dir = self.shader_dir.as_ref().filter(|dir| dir.is_dir())?;
        Some(runtime::shader_watch::ShaderWatch::new(
            dir.clone(),
            G::shaders(),
        ))
    }

    /// Reloads the game's images and sounds while it runs, in development (debug) builds, from its crate folder:
    /// run `cargo xtask assets <game>` after editing art and the window draws the new atlas pages from the next
    /// frame, as long as no image changed size (that moves the packed rectangles, which needs a rebuild). Saving a
    /// sound file named in the audio config replaces the sound for its next play. A file that cannot be read or
    /// decoded is reported and the old one stays. The simulation is never touched. Not on the web or iOS.
    pub fn asset_dir(mut self, path: impl Into<std::path::PathBuf>) -> Self {
        self.asset_dir = Some(path.into());
        self
    }

    /// The image and sound watch `run` starts: on in debug builds whenever [`Play::asset_dir`] is set and is a
    /// folder.
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
    pub fn asset_watch(&self) -> Option<runtime::asset_watch::AssetWatch> {
        let dir = self.asset_dir.as_ref().filter(|dir| dir.is_dir());
        let dir = dir.filter(|_| cfg!(debug_assertions))?;
        #[cfg(feature = "audio")]
        let sounds: Vec<(String, String)> = (self.sounds.as_ref())
            .and_then(|s| audio::AudioConfig::from_json(&s.config).ok())
            .map(|config| config.sounds.into_iter().collect())
            .unwrap_or_default();
        #[cfg(not(feature = "audio"))]
        let sounds: Vec<(String, String)> = Vec::new();
        Some(runtime::asset_watch::AssetWatch::new(dir.clone(), sounds))
    }

    /// Takes on-demand tools from `<dir>/tools`: panels that an agent makes to tune this game's config while it runs.
    /// F7 opens the last one, or a list of them, and closes it (unless `Game::TOOLS_KEY` is false); Shift and F7 give
    /// it the keyboard. A tool changes the running game at once, and [`Play::config_file`], which it needs, only when
    /// you press Apply or Done. Window and agent meet in `<dir>/.linterna`, which belongs in `.gitignore`.
    /// Available on desktop in debug builds and in release builds with the `tuning-tools` feature.
    pub fn tools(mut self, dir: impl Into<std::path::PathBuf>) -> Self {
        self.tools = Some(dir.into());
        self
    }

    /// The folder `run` takes tools from: the one given to [`Play::tools`], in a build that has them.
    pub fn tools_dir(&self) -> Option<&std::path::Path> {
        #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
        if runtime::tool_panel::AVAILABLE {
            return self.tools.as_deref();
        }
        None
    }

    /// Where F9 saves a bug report (the run's replay, its state and a screenshot), or `None` to turn the key
    /// off. By default `bug-reports/` in the folder the game was started from (F-95).
    pub fn bug_reports(mut self, dir: Option<std::path::PathBuf>) -> Self {
        self.bug_reports = dir;
        self
    }

    /// Starts the debug overlay shown (`true`) or hidden (`false`, the default). It shows the frame and tick times,
    /// ticks per second, the draw item count, the tick and the state hash in the top-left corner, and F3 shows and
    /// hides it unless the game sets `Game::DEBUG_OVERLAY_KEY` to false. It never changes a hash or a replay.
    pub fn debug_overlay(mut self, shown: bool) -> Self {
        self.debug_overlay = shown;
        self
    }

    /// Keeps the game's achievements and high scores (`Game::achievements`, `Game::score_tables`) in the
    /// `linterna-progress` save slot in `dir`, or nowhere with `None`. By default `saves` in [`data_dir`] for the
    /// game's name, or nowhere when the platform has none.
    pub fn progress_saves(mut self, dir: Option<std::path::PathBuf>) -> Self {
        self.progress = dir;
        self
    }

    /// The folder `run` keeps achievements and high scores in, if any (see [`Play::progress_saves`]).
    pub fn progress_dir(&self) -> Option<&std::path::Path> {
        self.progress.as_deref()
    }

    /// Shows short captions for sounds (`true`), off by default: each sound in the audio config with a `caption`
    /// shows it at the bottom of the screen for three seconds when it plays, with `<` or `>` for the side it comes
    /// from, at the player's text scale. Needs sound.
    pub fn captions(mut self, on: bool) -> Self {
        self.captions = on;
        self
    }

    /// Whether `run` shows sound captions ([`Play::captions`]).
    pub fn shows_captions(&self) -> bool {
        self.captions
    }

    /// Enables or disables the native screen-reader bridge (default `true`; lazy until assistive tech attaches).
    pub fn screen_reader(mut self, on: bool) -> Self {
        self.screen_reader = on;
        self
    }

    /// Adds host-side announcement specs overriding or extending `G::announcements()`.
    pub fn announcements(mut self, rules: Vec<ui::a11y::AnnouncementSpec>) -> Self {
        self.announcements = rules;
        self
    }

    /// The debug overlay `run` starts with: shown as [`Play::debug_overlay`] says, with the game's F3 setting.
    pub fn overlay(&self) -> runtime::overlay::DebugOverlay {
        runtime::overlay::DebugOverlay::for_game::<G>(self.debug_overlay)
    }

    /// Sells the game's products (`Game::products`) through this store, such as `linterna::store::on_device::<G>()`.
    /// What the player bought is kept in the [`Play::progress_saves`] folder. Without one, a game that lists
    /// products hears that the store is unavailable.
    #[cfg(feature = "store")]
    pub fn store(mut self, backend: impl ::store::StoreBackend + 'static) -> Self {
        self.store = Some(Box::new(backend));
        self
    }

    /// The game has a store (see [`Play::store`]).
    #[cfg(feature = "store")]
    pub fn has_store(&self) -> bool {
        self.store.is_some()
    }

    /// Sends the scores and achievements of a game that sets `Game::SOCIAL` to this platform, such as
    /// `linterna::social::on_device::<G>()`, and answers its `Social`. What was not sent yet is kept in the
    /// [`Play::progress_saves`] folder. Without one, such a game hears that the platform is unavailable.
    #[cfg(feature = "social")]
    pub fn social(mut self, backend: impl ::social::SocialBackend + 'static) -> Self {
        self.social = Some(Box::new(backend));
        self
    }

    /// Adds an integration: `service` gets the game's `ctx.ask("ask.<name>..", ..)` and answers in `Inputs::signal`.
    pub fn service(mut self, service: impl ::services::Service + 'static) -> Self {
        self.services.get_or_insert_default().add(Box::new(service));
        self
    }

    /// The services `run` gives the window, the store and the platform among them, taken out of this builder; `None` without any.
    pub fn take_services(&mut self) -> Option<::services::ServiceHost> {
        #[cfg(feature = "store")]
        if let Some(backend) = self.store.take() {
            let folder = self.progress.clone().map(saves::SaveFolder::new);
            let (game, products) = (G::NAME, G::products());
            let service = match folder {
                Some(folder) => ::store::StoreService::new(game, products, backend, folder),
                None => ::store::StoreService::new(game, products, backend, NoFolder),
            };
            self.services.get_or_insert_default().add(Box::new(service));
        }
        #[cfg(feature = "social")]
        if let Some(backend) = self.social.take().filter(|_| G::SOCIAL) {
            let folder = self.progress.clone().map(saves::SaveFolder::new);
            let service = ::social::SocialService::new(G::score_tables(), backend);
            let service = match folder {
                Some(folder) => service.sending(G::NAME, G::achievements(), folder),
                None => service.sending(G::NAME, G::achievements(), NoFolder),
            };
            self.services.get_or_insert_default().add(Box::new(service));
        }
        self.services.take()
    }

    /// Replaces the engine's default bindings (WASD, J or Shift and Space for player one, the arrows, `/` and Enter
    /// for player two, and gamepads) with `map`.
    pub fn bindings(mut self, map: bindings::ActionMap) -> Self {
        self.bindings = map;
        self
    }

    /// Adds one more source for `player`'s `action`, keeping the ones it has: `.bind(0, Action::MoveLeft,
    /// "key:ArrowLeft")` lets the first player run with the arrows too. Sources are written `key:<KeyCode>`,
    /// `mouse:<Left|Right|Middle>` or `pad:<button>`; a bad one is reported by [`Play::action_map`] and `run`.
    pub fn bind(mut self, player: usize, action: bindings::Action, source: &str) -> Self {
        self.binds.push((player, action, source.to_string()));
        self
    }

    /// The bindings `run` plays with: [`Play::bindings`] (or the defaults) plus every [`Play::bind`], plus Escape
    /// on player one's Back when the game sets `Game::ESCAPE` to `EscapeKey::Back`.
    pub fn action_map(&self) -> anyhow::Result<bindings::ActionMap> {
        let mut map = self.bindings.clone();
        for (player, action, source) in &self.binds {
            map.bind(*player, *action, bindings::InputSource::parse(source)?)?;
        }
        Ok(runtime::game_runner::window_bindings::<G>(map)?)
    }

    /// The session `run` starts: from the config file when there is one (writing it first if missing), else
    /// from the config given to [`play`], as also where the file cannot be written or read: a shipped game names a file in
    /// its author's source folder, which a player does not have and the Mac's App Sandbox keeps closed.
    pub fn session(&self) -> anyhow::Result<game::session::Session<G>> {
        let config = match &self.config_file {
            Some(path) if self.has_config_file(path)? => {
                runtime::config::load_config::<G>("{}", &self.common())?
            }
            _ => serde_json::to_value(&self.config)?,
        };
        Ok(game::session::Session::<G>::from_json(
            config,
            self.seed,
            G::TICK_RATE.max(1),
        )?)
    }

    /// Whether the config file can be used, once it has been written from the built-in config if it was missing.
    fn has_config_file(&self, path: &std::path::Path) -> anyhow::Result<bool> {
        let usable = if path.exists() {
            match std::fs::File::open(path) {
                Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => Err(e),
                // Any other trouble with a file that is there is for `load_config` to report.
                _ => Ok(()),
            }
        } else {
            std::fs::write(path, serde_json::to_string_pretty(&self.config)? + "\n")
        };
        if let Err(e) = &usable {
            eprintln!("using the built-in config: {}: {e}", path.display());
        }
        Ok(usable.is_ok())
    }

    fn common(&self) -> runtime::config::Common {
        runtime::config::Common {
            config: self.config_file.clone(),
            sets: Vec::new(),
            seed: self.seed,
        }
    }

    /// Reads the game's video clips (`Game::videos`) from this folder, in the window and in every capture it makes,
    /// before `LINTERNA_VIDEO_DIR`, the packaged `videos` folder and `videos/` in the current folder.
    pub fn video_dir(mut self, path: impl Into<std::path::PathBuf>) -> Self {
        self.videos = Some(path.into());
        self
    }

    /// Whether `run` opens the sound device: the game has `sounds` or video clips.
    #[cfg(feature = "audio")]
    pub fn opens_audio(&self) -> bool {
        self.sounds.is_some() || !G::videos().is_empty()
    }

    /// The folder `video_dir` set.
    pub fn videos_dir(&self) -> Option<&std::path::Path> {
        self.videos.as_deref()
    }

    /// Draws every scene of `Game::store_scenes`, each from the session `run` would start, at every App Store
    /// display size the right way up for `Game::ORIENTATION`, into `out` with no window (see
    /// [`app_store::capture`]). Returns the files written.
    pub fn app_store_screenshots(
        &self,
        out: &std::path::Path,
    ) -> anyhow::Result<Vec<std::path::PathBuf>> {
        let ui = self.ui_host();
        runtime::app_store::capture_in::<G>(
            || self.session(),
            &app_store::STORE_DISPLAYS,
            out,
            self.look(&ui),
        )
    }

    /// Draws every scene of `Game::store_scenes`, each from the session `run` would start, at every Google Play
    /// display size the right way up for `Game::ORIENTATION`, into `out` with no window. Returns the files written.
    pub fn play_store_screenshots(
        &self,
        out: &std::path::Path,
    ) -> anyhow::Result<Vec<std::path::PathBuf>> {
        let ui = self.ui_host();
        runtime::app_store::capture_in::<G>(
            || self.session(),
            &app_store::PLAY_STORE_DISPLAYS,
            out,
            self.look(&ui),
        )
    }

    /// Draws the game's widgets (`Game::ui`) with the theme in this JSON file, reloading it whenever it is saved
    /// while the game runs: a file that passes replaces the theme from the next frame, one that fails is reported
    /// with its line and column and the previous theme stays. Until the file exists, and when it is invalid at
    /// startup, the default theme draws. The simulation is never touched.
    pub fn ui_theme(mut self, path: impl Into<std::path::PathBuf>) -> Self {
        self.ui_theme = UiTheme::File(path.into());
        self
    }

    /// Draws the game's widgets with this theme JSON, usually embedded with `include_str!` (for the web and iOS,
    /// which have no files to watch). An invalid theme is reported and the default theme draws.
    pub fn ui_theme_json(mut self, json: &'static str) -> Self {
        self.ui_theme = UiTheme::Embedded(json);
        self
    }

    /// Resolves the widgets' string keys (`t("menu.play")`) through these string tables.
    pub fn ui_strings(mut self, catalog: locale::Catalog) -> Self {
        self.ui_strings = Some(catalog);
        self
    }

    /// Which of player one's buttons confirm, go back and change tabs in menus (by default Action or Start
    /// confirms and Back goes back).
    pub fn ui_controls(mut self, controls: ui::UiControls) -> Self {
        self.ui_controls = controls;
        self
    }

    /// What this game's captures look like, with `ui` from [`Play::ui_host`].
    fn look<'a>(&'a self, ui: &'a ui::Host) -> screenshot::Look<'a> {
        screenshot::Look {
            videos: self.videos.as_deref(),
            ui: Some(ui),
        }
    }

    /// The UI host `run` draws the widgets with: the theme, strings and controls set above, at 100% text in
    /// English. A theme file or JSON that does not load is reported here and the default theme is used.
    pub fn ui_host(&self) -> ui::Host {
        let env = ui::UiEnv {
            controls: self.ui_controls,
            ..ui::UiEnv::headless()
        };
        let strings = self.ui_strings.clone();
        let host = |theme| ui::Host::new(theme, strings.clone(), env.clone(), G::TICK_RATE);
        match &self.ui_theme {
            UiTheme::Default => host(ui::Theme::default()),
            UiTheme::Embedded(json) => {
                let (theme, error) = ui::Theme::load("ui theme", json, None);
                if let Some(e) = error {
                    eprintln!("ui theme not loaded, using the default: {e}");
                }
                host(theme)
            }
            UiTheme::File(path) => {
                let (watch, error) = ui::ThemeWatch::new(path, None);
                if let Some(e) = error {
                    eprintln!("ui theme not loaded, using the default: {e}");
                }
                host(ui::Theme::default()).watching(watch)
            }
        }
    }

    /// Plays the events the game emits with `TickCtx::emit` as these sounds.
    #[cfg(feature = "audio")]
    pub fn sounds(mut self, sounds: Sounds) -> Self {
        self.sounds = Some(sounds);
        self
    }

    /// Opens the window and plays until the window closes, or Escape unless the game owns it (`Game::ESCAPE`
    /// set to `EscapeKey::Back` makes Escape press player one's Back instead). Sound uses the default output device,
    /// or plays silently when there is none. With [`APP_STORE_SCREENSHOTS_ENV`] set to a folder it opens no window
    /// and writes [`Play::app_store_screenshots`] there instead, with [`CLIP_ENV`] set it writes that clip, and with
    /// [`repro::REPRO_ENV`] set it turns that bug report into a regression test.
    pub fn run(mut self) -> anyhow::Result<()> {
        if let Some(json) = std::env::var_os(repro::REPRO_ENV) {
            let request: repro::ReproRequest = serde_json::from_str(&json.to_string_lossy())?;
            print!("{}", request.run::<G>()?);
            return Ok(());
        }
        if let Some(json) = std::env::var_os(CLIP_ENV) {
            let request: ClipRequest = serde_json::from_str(&json.to_string_lossy())?;
            println!("{}", request.run_in::<G>(self.look(&self.ui_host()))?);
            return Ok(());
        }
        #[cfg(feature = "store")]
        if let Some(out) = std::env::var_os(STORE_PRODUCTS_ENV) {
            std::fs::write(out, store::products_json::<G>()?)?;
            return Ok(());
        }
        #[cfg(feature = "social")]
        if let Some(out) = std::env::var_os(SOCIAL_ENV) {
            std::fs::write(out, social::social_json::<G>()?)?;
            return Ok(());
        }
        if let Some(out) = std::env::var_os(APP_STORE_SCREENSHOTS_ENV) {
            for path in self.app_store_screenshots(std::path::Path::new(&out))? {
                println!("wrote {}", path.display());
            }
            return Ok(());
        }
        if let Some(out) = std::env::var_os(PLAY_STORE_SCREENSHOTS_ENV) {
            for path in self.play_store_screenshots(std::path::Path::new(&out))? {
                println!("wrote {}", path.display());
            }
            return Ok(());
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(out) = std::env::var_os(SPEED_TEST_ENV) {
            use runtime::speed_test::{SpeedTest, headless};
            let test = SpeedTest {
                sections: self.speed_test,
                file: Some(out.into()),
            };
            let report = headless::measure::<G>(&mut self.session()?, test, headless::SIZE)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
            return Ok(());
        }
        let session = self.session()?;
        #[cfg(feature = "audio")]
        let opens_audio = self.opens_audio();
        let watch_config = self
            .config_file
            .is_some()
            .then(|| runtime::config::ConfigWatch::new("{}", self.common()));
        let options = runtime::game_runner::PlayOptions {
            bindings: self.action_map()?,
            watch_config,
            #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
            shader_watch: self.shader_watch(),
            #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
            asset_watch: self.asset_watch(),
            #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
            tools: self.tools_dir().map(Into::into),
            quality: self.quality,
            bug_reports: self.bug_reports.clone(),
            debug_overlay: self.debug_overlay,
            captions: self.captions,
            screen_reader: self.screen_reader,
            announcements: self.announcements.clone(),
            progress: self.progress.clone().map(runtime::saves::SaveSlots::in_dir),
            ui: Some(self.ui_host()),
            launch: self.launch_driver(),
            services: self.take_services(),
            videos: self.videos,
            speed_test: (!self.speed_test.is_empty()).then(|| runtime::speed_test::SpeedTest {
                sections: self.speed_test,
                file: data_dir(G::NAME).map(|dir| dir.join(runtime::speed_test::FILE)),
            }),
            #[cfg(feature = "audio")]
            audio: match opens_audio {
                // A game with video and no audio config of its own plays its clips through an empty one.
                true => {
                    let sounds = self.sounds.unwrap_or_else(|| Sounds::new("{}"));
                    Some(sounds.player(audio::open_default_backend())?)
                }
                false => None,
            },
            ..Default::default()
        };
        #[cfg(feature = "cloud")]
        let cloud = self.cloud;
        #[cfg(not(feature = "cloud"))]
        let cloud = None;
        let saves = self.saves.map(|make| make(cloud));
        runtime::game_runner::play_with_saves(session, options, saves)
    }
}

#[cfg(feature = "window")]
impl<G: saves::SaveGame + 'static> Play<G> {
    /// Turns on progress saves in the window, kept in `saves/slots` in the game's data folder ([`data_dir`]): the
    /// game's `ctx.save_to(i)` and `ctx.load_from(i)` save to and load from its `SaveGame::SLOTS`, and F5 and F8
    /// quick-save and quick-load the slot `quick` (unless `SaveGame::QUICK_SAVE_KEYS` is false or the game binds
    /// those keys). A toast reports each one. Nothing happens where there is no data folder.
    pub fn saves(self) -> Self {
        match saves::SaveFolder::on_device(G::NAME) {
            Some(folder) => self.saves_in(folder),
            None => self,
        }
    }

    /// Progress saves are on (see [`Play::saves`]).
    pub fn has_saves(&self) -> bool {
        self.saves.is_some()
    }

    /// Like [`Play::saves`], keeping the slots in `store`.
    pub fn saves_in<S: saves::SaveStore + Send + 'static>(mut self, store: S) -> Self {
        self.saves = Some(Box::new(move |cloud: Option<CloudBox>| {
            let shared = saves::SharedStore::new(store);
            #[cfg(feature = "cloud")]
            let sync = cloud.map(|backend| cloud_task(G::NAME, shared.clone(), backend));
            #[cfg(not(feature = "cloud"))]
            let sync = cloud.map(|never| match never {});
            runtime::game_saves::hook_shared::<G, S>(shared, sync)
        }));
        self
    }
}

#[cfg(all(feature = "window", feature = "cloud"))]
impl<G: saves::SaveGame + 'static> Play<G> {
    /// Syncs the game's saves with `backend` (see [`saves::cloud`]) on a thread of its own: when the game starts,
    /// then after saves at most every 30 seconds, waiting longer while the cloud is unavailable. A toast reports
    /// conflicts (both saves are kept) and failures. Turns on [`Play::saves`] if no store was chosen.
    pub fn cloud(mut self, backend: impl cloud_saves::CloudBackend + 'static) -> Self {
        if self.saves.is_none() {
            self = self.saves();
        }
        self.cloud = Some(Box::new(backend));
        self
    }

    /// Cloud saves are on (see [`Play::cloud`]).
    pub fn has_cloud(&self) -> bool {
        self.saves.is_some() && self.cloud.is_some()
    }
}

/// The window's sync task for `game`'s slots in `store`.
#[cfg(all(feature = "window", feature = "cloud"))]
fn cloud_task<S: saves::SaveStore + Send + 'static>(
    game: &str,
    store: saves::SharedStore<S>,
    backend: CloudBox,
) -> runtime::game_saves::SyncTask {
    let mut paced = cloud_saves::PacedSync::new(game, store, backend);
    Box::new(move |wrote| {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        paced.poll(wrote, now.map_or(0, |d| d.as_millis() as u64))
    })
}

/// An audio config and the sound files it names, usually embedded with `include_str!` and `include_bytes!`.
/// The config's `events` map an event kind from `TickCtx::emit` to a sound, a bus and a volume.
#[cfg(feature = "audio")]
pub struct Sounds {
    config: String,
    files: Vec<(String, Vec<u8>)>,
}

#[cfg(feature = "audio")]
impl Sounds {
    /// Sounds from an audio config's JSON text.
    pub fn new(config_json: &str) -> Sounds {
        Sounds {
            config: config_json.to_string(),
            files: Vec::new(),
        }
    }

    /// Adds the WAV or Ogg Vorbis bytes for the sound the config calls `name`.
    pub fn file(mut self, name: &str, bytes: &[u8]) -> Sounds {
        self.files.push((name.to_string(), bytes.to_vec()));
        self
    }

    /// Checks the config, decodes every file and starts any configured music on `backend`.
    pub fn player<B: audio::AudioBackend>(
        &self,
        backend: B,
    ) -> anyhow::Result<audio::AudioPlayer<B>> {
        let config = audio::AudioConfig::from_json(&self.config)?;
        let mut player = audio::AudioPlayer::new(backend, config);
        for (name, bytes) in &self.files {
            player.load_sound_bytes(name, bytes)?;
        }
        player.start_configured_music();
        Ok(player)
    }
}
