#![forbid(unsafe_code)]
#![no_std]
//! The game API: a deterministic `Game` trait, its inputs, tick context, state hasher and draw list.

#[macro_use]
extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

pub mod a11y;
pub mod anim;
pub mod camera;
pub mod crank;
pub mod ctx;
pub mod d3;
pub mod dialogue;
pub mod draw;
pub mod drawing;
pub mod event_position;
pub mod face;
mod frame_cost;
pub mod haptics;
pub mod input;
pub mod launch;
pub mod moment;
pub mod motion;
pub mod net;
pub mod nineslice;
pub mod one_bit;
pub mod overrides;
pub mod parallax;
pub mod particles;
pub mod platform;
pub mod platformer;
mod prelude;
pub mod probe;
pub mod profile;
pub mod progress;
pub mod purchases;
pub mod query;
pub mod regression;
pub mod render;
pub mod replay;
pub mod repro;
pub mod save;
pub mod screen;
pub mod serde_3d;
pub mod serde_fx;
pub mod serde_pos;
pub mod session;
pub mod shake;
pub mod shell;
pub mod signal;
mod snapshots;
pub mod social;
pub mod sparks;
pub mod speed_test;
pub mod state_diff;
pub mod state_hash;
pub mod store;
pub mod text;
pub mod time_scale;
pub mod touch_controls;
pub mod touches;
pub mod trace;
pub mod transition;
pub mod ui;
pub mod video;
pub mod widget;

use crate::prelude::*;
pub use anim::{Clip, ClipFrame, Playback, millis_to_ticks};
pub use camera::Camera;
pub use content::{self, ContentLibrary, ContentSet};
pub use crank::Crank;
pub use ctx::{Event, Randomness, StateHasher, TickCtx};
pub use draw::{
    Atlas, AtlasRect, AtlasSprite, BlendMode, ClipRect, Color, DrawIds, DrawItem, DrawList,
    FillShape, OccluderShape, Rgba, SCREEN_SIZE, SourceRect, Space, SpriteId, StrokeRing,
    TextEffect, View, mesh_is_drawable,
};
pub use event_position::{EventPosition, EventPosition3d, EventPositions, EventPositions3d};
pub use face::Face;
pub use fixed::{Angle, Fx, WorldPos};
pub use frame_cost::FrameCost;
pub use input::{
    ButtonEdges, Finger, Inputs, MouseInput, PlayerInput, UiAction, UiDir, UiText, WidgetId,
    buttons, mouse_buttons,
};
pub use motion::Motion;
pub use net::{NetInputs, Netplay};
pub use nineslice::NineSlice;
pub use parallax::Parallax;
pub use particles::{Emitter, EmitterConfig, Particle, ParticleShape};
pub use platformer::{Jump, JumpConfig, JumpStep};
pub use render::{RenderPlan, ShaderSource};
pub use screen::{
    Fold, Placement, Screen, ScreenAlign, ScreenFit, ScreenSetup, ScreenView, WindowView,
};
pub use serde_3d::{
    QuatFxSchema, Vec3FxSchema, WorldPos3Schema, serde_pos3, serde_quat, serde_vec3,
};
pub use shake::ScreenShake;
pub use shell::{RunEnd, SaveSlot, Settings, Shell, ShellPhase};
pub use signal::{Signal, SignalKind};
pub use sparks::{HitSparks, Spark};
pub use state_hash::HashState;
pub use store::StoreScene;
pub use time_scale::TimeScale;
pub use ui::{Ui, UiDraw, UiRect, UiTick};
pub use widget::{UiState, UiTree};

/// A rejected configuration, naming the field and what is wrong with it.
#[derive(thiserror::Error, Debug)]
pub enum ConfigError {
    #[error("{field}: {problem}")]
    Invalid { field: String, problem: String },
}

impl ConfigError {
    /// `value` when it lies in `min..=max`, otherwise an error naming `field` and the range ("must be 1 to 40").
    pub fn range<T: PartialOrd + core::fmt::Display>(
        field: &str,
        value: T,
        min: T,
        max: T,
    ) -> Result<T, ConfigError> {
        if min <= value && value <= max {
            return Ok(value);
        }
        Err(ConfigError::Invalid {
            field: field.into(),
            problem: format!("must be {min} to {max}"),
        })
    }
}

/// What Escape does in a desktop window and in the browser, chosen per game with [`Game::ESCAPE`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EscapeKey {
    /// Escape closes the window before the game sees it (the default). In the browser it does nothing.
    Quits,
    /// Escape presses player one's Back button ([`buttons::BACK`]), so the game can pause or go back. The window
    /// still closes with its close button or the system's quit shortcut, such as Cmd+Q on macOS.
    Back,
}

/// A deterministic fixed-step game. All state arithmetic goes through `fixed`, and all randomness
/// through `TickCtx::rand`, so the same config, seed and inputs always give the same hashes.
pub trait Game: Sized {
    type Config: serde::Serialize + serde::de::DeserializeOwned + schemars::JsonSchema;
    type State: Clone + serde::Serialize;
    const NAME: &'static str;
    /// The game's own version, recorded in bug reports (BR-1): empty by default; a game sets it to
    /// `env!("CARGO_PKG_VERSION")`. Sessions, hashing and replays never read it.
    const VERSION: &'static str = "";
    /// Fixed ticks per second; the runner's TickClock uses it.
    const TICK_RATE: u32;
    /// What Escape does in a desktop window and in the browser: [`EscapeKey::Quits`] by default, or
    /// [`EscapeKey::Back`] for a game that pauses or goes back on Escape. Sessions, hashing and replays never read it.
    const ESCAPE: EscapeKey = EscapeKey::Quits;
    /// Which way up the game is played on a phone or tablet: landscape by default. Sessions never read it.
    const ORIENTATION: platform::Orientation = platform::Orientation::Landscape;
    /// What touches do: on-screen controls pressing keys by default, or the pointer. Sessions never read it.
    const TOUCH: platform::TouchMode = platform::TouchMode::Controls;
    /// Whether a player may move, resize, fade and swap the on-screen touch controls: true for `TouchMode::Controls`,
    /// which the engine draws, and false for the other modes. A `DualControls` or `Pinball` game draws its own
    /// buttons, so it sets this to true once it draws them at [`progress::DrawCtx::touch_controls`]. Sessions, hashing
    /// and replays never read it.
    const TOUCH_ADJUST: bool = matches!(Self::TOUCH, platform::TouchMode::Controls);
    /// Whether hosts read the phone's motion sensors into [`Inputs::motion`]: false by default, and then no host
    /// starts a sensor or asks the player for permission. Sessions never read it.
    const MOTION: bool = false;
    /// Whether hosts watch the player's face with the front camera into [`Inputs::face`]: false by default, and then
    /// no host starts the camera or asks the player for permission. Sessions never read it.
    const FACE: bool = false;
    /// Whether hosts read a crank into [`Inputs::crank`]: false by default. On a computer the mouse wheel and the `[`
    /// and `]` keys then turn a pretend one. Sessions never read it.
    const CRANK: bool = false;
    /// Whether a phone or tablet keeps its screen on while the game is in front: by default true for a game played
    /// with [`Game::MOTION`] or [`Game::FACE`], whose player may not touch the screen for minutes. Sessions never
    /// read it.
    const KEEP_AWAKE: bool = Self::MOTION || Self::FACE;
    /// The virtual screen `Space::Screen` draws on and how hosts place it (E5): [`Screen::LANDSCAPE`] by default,
    /// or [`Screen::PORTRAIT`] for a portrait frame. Sessions, hashing and replays never read it.
    const SCREEN: Screen = Screen::LANDSCAPE;
    /// Draws the game in black and white, for a one-bit display: `None` by default, which is colour. Every host then
    /// makes the same picture, exactly [`Game::SCREEN`] pixels. Sessions, hashing and replays never read it.
    const ONE_BIT: Option<one_bit::OneBit> = None;
    /// Whether the window and the web player show their own small toast when an achievement unlocks: true by default.
    /// A game that announces its achievements itself sets it to false; they are kept all the same. Sessions, hashing
    /// and replays never read it.
    const ACHIEVEMENT_TOASTS: bool = true;
    /// Whether F3 shows and hides the debug overlay in the desktop window and the web player: true by default. A
    /// game that uses F3 itself sets it to false and gets the key. Sessions, hashing and replays never read it.
    const DEBUG_OVERLAY_KEY: bool = true;
    /// Whether Backquote opens and closes the developer console in the desktop window and the web player: true by
    /// default. A game that uses Backquote itself sets it to false and gets the key. Sessions, hashing and replays
    /// never read it.
    const DEV_CONSOLE_KEY: bool = true;
    /// Whether F7 opens and closes the on-demand tools in a desktop window with tools enabled: true by default.
    /// A game that uses F7 itself sets it to false and gets the key. Sessions, hashing and replays never read it.
    const TOOLS_KEY: bool = true;
    /// Whether the window and the web player measure what frames cost and hand it to the drawing functions
    /// ([`progress::DrawCtx::cost`]), for a game that draws less on a slow device: false by default, and then the
    /// graphics card is not asked for its times, which has a cost of its own. Sessions, hashing and replays never read
    /// it.
    const FRAME_COST: bool = false;
    /// Whether hosts build a launch context (E4) for each session, keep the game's profile and cycle its sessions.
    /// Off by default, which keeps everything as it was. Sessions never read it.
    const LAUNCH_CONTEXT: bool = false;
    /// A background of at least this many seconds lets a host start a new session at the next restartable point
    /// ([`Game::restartable`]). 30 minutes by default. Sessions never read it.
    const BACKGROUND_RESTART_SECS: u32 = 1800;
    /// The entry points a host may start the first session at by name, besides entry 0, for a link such as a web
    /// page's `?entry=daily` (`web::start_at_entry`): `&[("daily", DAILY)]`. Empty by default; only games with
    /// `LAUNCH_CONTEXT` take one ([`launch::entry_named`]). The entry is in the session's launch context, so its
    /// replay holds it. Sessions never read this list.
    const LAUNCH_ENTRIES: &'static [(&'static str, u32)] = &[];
    /// Online play. Off by default; sessions, hashing and replays never read it.
    const NETPLAY: Netplay = Netplay::OFF;
    /// The config an online match uses, given the room host's config (rule 2). Identity by default; a game whose
    /// default config gives a slot to a bot or a local menu changes that here (Pong makes both sides human).
    fn online_config(config: Self::Config) -> Self::Config {
        config
    }
    fn init(config: &Self::Config, seed: u32) -> Result<Self::State, ConfigError>;
    /// Builds the first state with the host's launch context. By default it ignores the context and calls `init`; a
    /// game with `LAUNCH_CONTEXT` writes `init` as this with `LaunchContext::default()`.
    fn init_launched(
        config: &Self::Config,
        seed: u32,
        launch: &launch::LaunchContext,
    ) -> Result<Self::State, ConfigError> {
        let _ = launch;
        Self::init(config, seed)
    }
    /// Builds the first state with the session's content packs (mods and runtime content contract, rule 14). By
    /// default it ignores the content and calls `init_launched` with the launch context, or `init` without one, so a
    /// game that never mentions content behaves exactly as before. A game that reads packs uses its embedded assets
    /// wherever the set has no file.
    fn init_content(
        config: &Self::Config,
        seed: u32,
        launch: Option<&launch::LaunchContext>,
        content: &ContentSet,
    ) -> Result<Self::State, ConfigError> {
        let _ = content;
        match launch {
            Some(launch) => Self::init_launched(config, seed, launch),
            None => Self::init(config, seed),
        }
    }
    /// Turns a saved profile into the current format: the game's migration and validation. An error means the save
    /// is unreadable, so the host sets it aside and launches with no profile. By default the save is used as it is.
    fn read_profile(saved: serde_json::Value) -> Result<serde_json::Value, String> {
        Ok(saved)
    }
    /// The profile a host saves after a tick that called `TickCtx::save_profile`; `None` saves nothing.
    fn profile(_state: &Self::State) -> Option<serde_json::Value> {
        None
    }
    /// Whether a host may end the session now and start a fresh one after a date change or a long background. Never
    /// true while a run, a permission flow or anything else that must not be cut short is in progress.
    fn restartable(_state: &Self::State) -> bool {
        false
    }
    /// A save is being loaded into a live host that keeps this game's profile. A game that keeps a copy of its
    /// profile in its state replaces that copy here with the host's ([`launch::HostProfile::Latest`]), clears it
    /// (`Empty`) or keeps the save's (`Unknown`), so a later `PROFILE` tick never writes the save's older records
    /// over the player's. An error refuses the load. By default every load is refused: only games with
    /// `LAUNCH_CONTEXT` get here, and the engine cannot tell whether a state holds a profile copy. A launch game
    /// that keeps none returns `Ok(())`.
    fn adopt_profile(
        _state: &mut Self::State,
        _host: launch::HostProfile<'_>,
    ) -> Result<(), String> {
        Err("this game does not say how a loaded save takes the player's profile (Game::adopt_profile)".into())
    }
    /// Takes new tuning into a running game (on-demand tools contract, rule 14): puts what `config` tunes into
    /// `state` and returns `true`, and play goes on from this tick. `state` is a copy, used only on `true`, and
    /// `config` has passed [`Game::init_content`]. The default returns `false`, and the engine then plays the
    /// recorded inputs again from tick 0 on the new config. Ticks and replays never call it.
    fn retune(_state: &mut Self::State, _config: &Self::Config) -> bool {
        false
    }
    fn tick(state: &mut Self::State, inputs: &Inputs, ctx: &mut TickCtx);
    fn hash(state: &Self::State, h: &mut StateHasher);
    /// How many bytes `state` keeps in shared memory that `previous`, an earlier state of the same session, does not
    /// hold, for a state with parts that clones share, such as [`d3::Field3`] (its `bytes_beside` answers this).
    /// A recorded session keeps up to 64 automatic snapshots and thins them when these numbers add up to
    /// more than the 64 MiB budget. Explicit edit checkpoints stay alongside them.
    /// Zero by default. Hashing and replays never read it.
    fn snapshot_bytes(_state: &Self::State, _previous: &Self::State) -> u64 {
        0
    }
    fn draw(_state: &Self::State, _out: &mut DrawList) {}
    fn view(_state: &Self::State) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(10),
        }
    }
    fn draw_3d(_state: &Self::State, _out: &mut d3::DrawList3d) {}
    fn draw_3d_with(state: &Self::State, _ctx: &progress::DrawCtx, out: &mut d3::DrawList3d) {
        Self::draw_3d(state, out);
    }
    fn pointer_3d(_state: &Self::State) -> Option<d3::PointerMode3d> {
        None
    }
    fn spatial_3d(_state: &Self::State, _out: &mut d3::SpatialWorld3d) {}
    /// Draws for the device the game is on, such as "Tap" prompts on a touch screen or a HUD kept inside the safe
    /// area. Runners call this; by default it is `draw`. `platform` is not state, so it must change only what is
    /// drawn.
    fn draw_on(state: &Self::State, platform: &platform::Platform, out: &mut DrawList) {
        let _ = platform;
        Self::draw(state, out);
    }
    /// Draws for the device and also for the safe part of the world view (M-30), for a game whose HUD is placed in
    /// world units. The windowed runner calls this; by default it is `draw_on`. Like `platform`, `view` is not
    /// state, so it must change only what is drawn.
    fn draw_in(
        state: &Self::State,
        platform: &platform::Platform,
        view: &platform::SafeView,
        out: &mut DrawList,
    ) {
        let _ = view;
        Self::draw_on(state, platform, out);
    }
    /// Draws with everything the runner knows besides the state ([`progress::DrawCtx`]): the device, the safe
    /// view, and the device's saved achievements and high scores, for a high-score table or an achievements list.
    /// The window and web runners call this; by default it ignores the record and is `draw_in` (or `draw_on`
    /// without a safe view). Like `platform`, the record is not state, so it must change only what is drawn.
    fn draw_with(state: &Self::State, ctx: &progress::DrawCtx, out: &mut DrawList) {
        ctx.draw_without_record::<Self>(state, out);
    }
    /// The coordinate space live input records for the mouse. UI games can choose
    /// [`Space::Screen`] for virtual pixel coordinates.
    fn mouse_space(_state: &Self::State) -> Space {
        Space::World
    }
    /// Whether the game needs Start for its own action at this point, such as restarting
    /// a finished match. The shell can still pause on Back.
    fn reserves_start(_state: &Self::State) -> bool {
        false
    }
    /// The game's clips, generated as `static VIDEOS: VideoSet` in its `src/videos.rs`. The default is
    /// `VideoSet::EMPTY`, so a game without video compiles and draws as before. Presentation only: sessions,
    /// hashing and replays never read it.
    fn videos() -> &'static video::VideoSet {
        &video::VideoSet::EMPTY
    }

    /// Whether video captions should be drawn for this state. Hosts still advance the video timeline
    /// and draw sound captions when video captions are hidden.
    fn show_video_captions(_state: &Self::State) -> bool {
        true
    }

    /// Optional audio volumes for the player to apply outside the game simulation.
    fn audio_settings(_state: &Self::State) -> Option<Settings> {
        None
    }
    /// How the game wants to be drawn now: its 3D detail, and its frame rate on a phone. The default leaves both to
    /// the engine. A graphics setting in the game's own menu goes here, from the state.
    fn drawing(_state: &Self::State) -> drawing::Drawing {
        drawing::Drawing::default()
    }
    /// The colour of everything nothing is drawn on; `None` keeps the renderer's default.
    fn background(_state: &Self::State) -> Option<Color> {
        None
    }
    /// The world's base light level, from 0 (dark) to 255 (daylight).
    /// World lights add to this level. Screen items keep their original colours.
    fn ambient(_state: &Self::State) -> u8 {
        255
    }

    /// One world position to mark the old future by after a development rewind branches (runtime `rewind`), such
    /// as the player or the ball; `None`, the default, draws no ghost.
    fn ghost(_state: &Self::State) -> Option<WorldPos> {
        None
    }

    fn ghost_3d(_state: &Self::State) -> Option<fixed::WorldPos3> {
        None
    }

    /// Simulation ticks to run per wall-clock tick slot (1 normally; greater than 1 for fast-forward).
    /// Runners step the same fixed tick length multiple times so hashes and replays stay identical.
    fn tick_scale(_state: &Self::State) -> u32 {
        1
    }
    /// Whether the player is playing now, rather than on a menu, a title or an end screen of the game's own. A host
    /// passes it on to who asks, such as a games site; it changes nothing in the game.
    fn in_play(_state: &Self::State) -> bool {
        true
    }
    /// When a run ends (for example, player death), returns the summary for the shell's end screen.
    fn run_end(_state: &Self::State) -> Option<RunEnd> {
        None
    }
    /// Draws the title screen that [`Shell`] shows behind its Play and Settings buttons, which sit in the
    /// middle of the virtual screen from y 280 down. The default writes [`Game::NAME`] large near the top; a game
    /// can draw its own logo, art or world here instead, in either space, with draw ids of 100 and up (the menu
    /// uses the ones below).
    fn draw_title(_state: &Self::State, out: &mut DrawList) {
        shell::draw_heading(out, Self::NAME);
    }
    /// Writes what the renderer needs beyond the draw list: cameras, render targets, post passes and material
    /// parameters. Runners call it on a cleared plan right after `draw` for every tick; sessions, hashing and
    /// replays never do. The default asks for nothing, so the game draws as it always has.
    fn render(_state: &Self::State, _plan: &mut RenderPlan) {}
    /// Declares the game's widgets from its state: structure only, no layout and no formatted strings. It must not
    /// panic on any state. `Session::step` checks recorded UI actions against this tree, and hosts lay it out and
    /// draw it. The default declares nothing.
    fn ui(_state: &Self::State, _ui: &mut UiTree) {}
    /// The scenes `cargo xtask screenshots <game> --app-store` captures at each App Store display size, in order.
    /// The default is one, the first state (`title`). Sessions never read it.
    fn store_scenes() -> Vec<StoreScene> {
        vec![StoreScene::new("title")]
    }
    /// The game's WGSL materials and post passes, usually embedded with `include_str!`.
    fn shaders() -> &'static [ShaderSource] {
        &[]
    }
    /// The game's achievements, reported from `tick` by index with `TickCtx::unlock` and `TickCtx::progress`. The
    /// default is none. Sessions never read it.
    fn achievements() -> &'static [progress::Achievement] {
        &[]
    }
    /// The game's high-score tables, reported from `tick` by index with `TickCtx::submit_score`. The default is
    /// none. Sessions never read it.
    fn score_tables() -> &'static [progress::ScoreTable] {
        &[]
    }
    /// Whether achievements and scores also go to the player's platform, such as Game Center, and the game keeps a
    /// [`social::Social`] in its state. Off, the game hosts nothing for it. Sessions never read it.
    const SOCIAL: bool = false;
    /// What the game sells: unlocks, consumables and subscriptions, asked about and bought by index with a
    /// [`purchases::Purchases`] in the game's state. The default is nothing. Sessions never read it.
    fn products() -> &'static [purchases::Product] {
        &[]
    }
    /// Declares event-to-announcement rules resolved by the host via `locale::Catalog`. When the same `event`
    /// appears more than once, the last entry wins. Sessions, hashing and replays never read it.
    fn announcements() -> &'static [a11y::Announcement] {
        &[]
    }
}
