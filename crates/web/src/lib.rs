#![forbid(unsafe_code)]
//! Linterna in the browser: the same game, the same simulation, drawn into a canvas with wgpu (WebGPU, or WebGL2 as
//! the fallback) on winit's web event loop.

pub mod a11y;
#[cfg(target_arch = "wasm32")]
mod a11y_dom;
pub mod dev_tools;
#[cfg(target_arch = "wasm32")]
mod gfx;
pub mod haptics;
pub mod input;
pub mod launch;
pub mod lifecycle;
pub mod moment;
pub mod motion;
pub mod online;
#[cfg(target_arch = "wasm32")]
mod player;
pub mod playing;
pub mod progress;
mod registry;
pub mod render_check;
pub mod saves;
pub mod screen;
pub mod services;
pub mod settings;
pub mod text;
pub mod touch;
pub mod touch_controls;
pub mod video;

use game::{EscapeKey, Event, Game, Inputs, buttons};
use runtime::bindings::ActionMap;
use runtime::config::{Common, session_at};
use wasm_bindgen::prelude::wasm_bindgen;

pub use moment::{MomentReport, open_moment};
pub use registry::{GameEntry, SoundsFn, built_in, game_names, register, registered_audio_player};

/// Parses a JSON bindings config into an `ActionMap`.
pub fn parse_bindings_json(json: &str) -> Result<ActionMap, String> {
    ActionMap::from_json(json).map_err(|e| e.to_string())
}

/// Converts a legacy full-map import into the shared live map, optionally adding Shell Escape.
pub fn live_bindings(
    legacy: &ActionMap,
    shell: bool,
) -> Result<runtime::input::ActionMap, runtime::bindings::BindingsError> {
    let map = if shell {
        runtime::game_runner::shell_bindings(legacy.clone())?
    } else {
        legacy.clone()
    };
    runtime::input::import_legacy(&map)
}

/// The live map the player plays `G` with: Escape is player one's Back too when the game owns it ([`Game::ESCAPE`]),
/// as in the desktop window, or when `shell` says that the game runs in a shell.
pub fn game_live_bindings<G: Game>(
    legacy: &ActionMap,
    shell: bool,
) -> Result<runtime::input::ActionMap, runtime::bindings::BindingsError> {
    live_bindings(legacy, shell || G::ESCAPE == EscapeKey::Back)
}

/// Replaces the active browser key/mouse bindings from a JSON string.
#[wasm_bindgen]
pub fn set_bindings(json: &str) -> Result<(), wasm_bindgen::JsValue> {
    let map = parse_bindings_json(json).map_err(wasm_bindgen::JsValue::from)?;
    #[cfg(target_arch = "wasm32")]
    player::set_bindings(map);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = map;
    Ok(())
}

thread_local! {
    static CAPTIONS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static SCREEN_READER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static PAUSED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static LINK_WANTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static LINK: std::cell::RefCell<Option<Result<String, String>>> = const { std::cell::RefCell::new(None) };
}

/// Pauses (`true`) or resumes the browser player: while paused no tick runs, and the frame keeps drawing.
#[wasm_bindgen]
pub fn set_paused(paused: bool) {
    PAUSED.with(|p| p.set(paused));
}

/// Whether the player is paused ([`set_paused`]; a moment starts paused).
pub fn paused() -> bool {
    PAUSED.with(|p| p.get())
}

/// Asks the player for a link to the moment it shows; the next frame makes it ([`take_moment_link`]).
#[wasm_bindgen]
pub fn request_moment_link() {
    LINK_WANTED.with(|w| w.set(true));
}

/// Whether a link was asked for since the last call (the player's frame).
pub fn take_link_request() -> bool {
    LINK_WANTED.with(|w| w.replace(false))
}

/// The player's answer to [`request_moment_link`].
pub fn offer_moment_link(link: Result<String, String>) {
    LINK.with(|l| *l.borrow_mut() = Some(link));
}

/// The requested link's fragment (without `#`), `""` while it is not ready, or `error: ...`; taking it clears it.
#[wasm_bindgen]
pub fn take_moment_link() -> String {
    match LINK.with(|l| l.borrow_mut().take()) {
        None => String::new(),
        Some(Ok(link)) => link,
        Some(Err(e)) => format!("error: {e}"),
    }
}

/// Plays a moment in the canvas, paused at its tick: `fragment` is the link's fragment and `file_text` the fetched
/// run of a `file` link ([`moment_file`]), else empty. One game per page, as with [`start`].
#[wasm_bindgen]
pub fn start_moment(
    canvas_id: &str,
    game: &str,
    fragment: &str,
    file_text: &str,
) -> Result<(), wasm_bindgen::JsValue> {
    let file = Some(file_text).filter(|t| !t.is_empty()).map(String::from);
    #[cfg(target_arch = "wasm32")]
    let result =
        player::start_moment(canvas_id, game, fragment, file).map_err(|e| format!("{e:#}").into());
    #[cfg(not(target_arch = "wasm32"))]
    let result = {
        let _ = (canvas_id, game, fragment, file);
        Err("the browser build only runs on wasm32".into())
    };
    result
}

/// Shows (`true`) or hides sound captions in the browser player; off until called. Turning them off clears any
/// shown. The page calls it from its own accessibility setting.
#[wasm_bindgen]
pub fn set_captions(on: bool) {
    CAPTIONS.with(|c| c.set(on));
}

/// Whether sound captions are on ([`set_captions`]).
pub fn captions_on() -> bool {
    CAPTIONS.with(|c| c.get())
}

/// Enables (`true`) or disables (`false`, the default) the browser DOM/ARIA screen-reader mirror.
#[wasm_bindgen]
pub fn set_screen_reader(on: bool) {
    SCREEN_READER.with(|s| s.set(on));
}

/// Whether the browser screen-reader mirror is on ([`set_screen_reader`]).
pub fn screen_reader_on() -> bool {
    SCREEN_READER.with(|s| s.get())
}

/// Games that can be played in the browser: those this build has a feature for (every one by default).
pub const GAMES: &[&str] = &[
    #[cfg(feature = "pong")]
    "pong",
    #[cfg(feature = "lantern")]
    "lantern",
    #[cfg(feature = "playground")]
    "playground",
    #[cfg(feature = "teatime")]
    "teatime",
    #[cfg(feature = "garden")]
    "garden",
    #[cfg(feature = "video_demo")]
    "video_demo",
];

/// DOM gesture events attached directly to the canvas to resume Web Audio synchronously (Safari requirement).
pub const AUDIO_UNLOCK_EVENTS: &[&str] = &["pointerdown", "keydown"];

/// The tick whose state hash the demo page checks against the desktop value.
pub const CHECKPOINT_TICK: u32 = 3600;

/// The checkpoint tick for `game`: 600 for Lantern (the bot's seed 1 run is over by then), `CHECKPOINT_TICK` else.
pub fn checkpoint_tick(game: &str) -> u32 {
    match game {
        "lantern" => 600,
        other => registry::registered(other).map_or(CHECKPOINT_TICK, |g| g.checkpoint),
    }
}

/// True when someone plays: unless `sets` hand every player to a bot (`/bot=true` for Lantern, `/p1="bot"` and
/// `/p2="bot"` for Pong, the last set of each path winning). An attended game waits while the canvas is unfocused, so
/// it never runs on before the player has clicked in; a bot match to watch runs regardless.
pub fn attended(sets: &[String]) -> bool {
    let last = |path: &str| {
        sets.iter()
            .rev()
            .find_map(|s| s.strip_prefix(path)?.strip_prefix('=').map(str::trim))
    };
    let bot = |path: &str| last(path) == Some("\"bot\"");
    last("/bot") != Some("true") && !(bot("/p1") && bot("/p2"))
}

/// Whether wall-clock time advances the simulation this frame: an attended game only while the canvas has focus.
/// Skipping time only delays ticks; it never changes a tick's inputs, so the run stays deterministic.
pub fn runs(attended: bool, focused: bool) -> bool {
    !attended || focused
}

/// Plays `game` in the canvas with the given id. `sets` are `--set`-style config overrides, the same strings as on the
/// command line (`/p1="bot"` and `/p2="bot"` make a computer against computer match to watch). Returns at once; the
/// game runs on the browser's event loop. One game per page: call this once.
#[wasm_bindgen]
pub fn start(
    canvas_id: &str,
    game: &str,
    seed: u32,
    sets: Vec<String>,
) -> Result<(), wasm_bindgen::JsValue> {
    #[cfg(target_arch = "wasm32")]
    let result = player::start(canvas_id, game, seed, sets).map_err(|e| format!("{e:#}").into());
    #[cfg(not(target_arch = "wasm32"))]
    let result = {
        let _ = (canvas_id, game, seed, sets);
        Err("the browser build only runs on wasm32".into())
    };
    result
}

/// Plays `game` online in the canvas: `action` `"host"` creates a room on the relay at `lobby_url` (`ws://` or
/// `wss://`), `"join"` joins the room with `code`. Returns at once after the checks (`online::plan_start`); the
/// match runs on the browser's event loop and `online_status` reports it. One game per page.
#[wasm_bindgen]
pub fn start_online(
    canvas_id: &str,
    game: &str,
    lobby_url: &str,
    name: &str,
    action: &str,
    code: &str,
) -> Result<(), wasm_bindgen::JsValue> {
    #[cfg(all(target_arch = "wasm32", feature = "pong"))]
    let result = online::plan_start(game, lobby_url, name, action, code)
        .and_then(|plan| online::play::start(canvas_id, plan))
        .map_err(|e| e.into());
    // Without Pong no game plays online, so the checks refuse every request.
    #[cfg(all(target_arch = "wasm32", not(feature = "pong")))]
    let result = {
        let _ = canvas_id;
        online::plan_start(game, lobby_url, name, action, code)
            .map(drop)
            .map_err(|e| e.into())
    };
    #[cfg(not(target_arch = "wasm32"))]
    let result = {
        let _ = (canvas_id, game, lobby_url, name, action, code);
        Err("the browser build only runs on wasm32".into())
    };
    result
}

/// [`start`] with the first session at the launch entry `entry` names among the game's `Game::LAUNCH_ENTRIES`, for
/// a link that starts a mode (a page passes its `?entry=` query parameter). The entry is in the session's launch
/// context, so its replay holds it, as on the desktop. An entry the game does not declare, or any entry for a game
/// without launch contexts, is refused with the valid names and nothing starts.
#[wasm_bindgen]
pub fn start_at_entry(
    canvas_id: &str,
    game: &str,
    seed: u32,
    sets: Vec<String>,
    entry: &str,
) -> Result<(), wasm_bindgen::JsValue> {
    launch_entry(game, entry)?;
    #[cfg(target_arch = "wasm32")]
    let result = player::start_at_entry(canvas_id, game, seed, sets, entry)
        .map_err(|e| format!("{e:#}").into());
    #[cfg(not(target_arch = "wasm32"))]
    let result = {
        let _ = (canvas_id, seed, sets);
        Err("the browser build only runs on wasm32".into())
    };
    result
}

/// The online match's status as JSON (`online::status_json`): `{"phase": "idle", ...}` before `start_online`.
#[wasm_bindgen]
pub fn online_status() -> String {
    online::online_status()
}

/// The entry point `entry` names for the game called `game_name` (see [`start_at_entry`]), or why it is refused.
pub fn launch_entry(game_name: &str, entry: &str) -> Result<u32, String> {
    use game::launch::entry_named;
    match game_name {
        #[cfg(feature = "pong")]
        "pong" => entry_named::<pong::Pong>(entry),
        #[cfg(feature = "lantern")]
        "lantern" => entry_named::<lantern::Lantern>(entry),
        #[cfg(feature = "playground")]
        "playground" => entry_named::<playground::Playground>(entry),
        #[cfg(feature = "teatime")]
        "teatime" => entry_named::<teatime::Teatime>(entry),
        other => match registry::registered(other) {
            Some(g) => (g.entry_named)(entry),
            None => Err(registry::unknown(other)),
        },
    }
}

/// Teatime's built-in default config.
#[cfg(feature = "teatime")]
pub(crate) const TEATIME_CONFIG: &str = include_str!("../../teatime/teatime.json");

/// The audio player for a game that has sounds (Pong and Teatime), built on `backend`; `None` for a
/// silent game.
pub fn game_audio_player<B: audio::AudioBackend>(
    game_name: &str,
    backend: B,
) -> Option<anyhow::Result<audio::AudioPlayer<B>>> {
    match game_name {
        #[cfg(feature = "pong")]
        "pong" => Some(pong::sounds::audio_player(backend)),
        #[cfg(feature = "teatime")]
        "teatime" => Some(teatime::sounds::sounds().player(backend)),
        // No sounds of its own, but its clips have sound.
        #[cfg(feature = "video_demo")]
        "video_demo" => Some(Ok(audio::AudioPlayer::new(backend, Default::default()))),
        _ => {
            let _ = backend;
            None
        }
    }
}

pub(crate) fn validate_restart<G: game::Game>(
    default_json: &str,
    sets: &[String],
) -> Result<(), String> {
    let common = Common {
        sets: sets.to_vec(),
        ..Common::default()
    };
    session_at::<G>(default_json, &common, 0)
        .map(|_| ())
        .map_err(|e| format!("{e:#}"))
}

/// Checks that `sets` are valid overrides for the named game without starting it.
pub fn restart_overrides(game_name: &str, sets: &[String]) -> Result<(), String> {
    match game_name {
        #[cfg(feature = "pong")]
        "pong" => validate_restart::<pong::Pong>(include_str!("../../pong/pong.json"), sets),
        #[cfg(feature = "lantern")]
        "lantern" => {
            validate_restart::<lantern::Lantern>(include_str!("../../lantern/lantern.json"), sets)
        }
        #[cfg(feature = "playground")]
        "playground" => validate_restart::<playground::Playground>(
            include_str!("../../playground/playground.json"),
            sets,
        ),
        #[cfg(feature = "teatime")]
        "teatime" => validate_restart::<teatime::Teatime>(TEATIME_CONFIG, sets),
        other => match registry::registered(other) {
            Some(g) => (g.validate_restart)(g.config, sets),
            None => Err(registry::unknown(other)),
        },
    }
}

/// Asks the running browser game to re-initialise from its default config with these overrides on the next frame.
#[wasm_bindgen]
pub fn restart(sets: Vec<String>) -> Result<(), wasm_bindgen::JsValue> {
    #[cfg(target_arch = "wasm32")]
    let result = player::restart(sets).map_err(|e| format!("{e:#}").into());
    #[cfg(not(target_arch = "wasm32"))]
    let result = {
        let _ = sets;
        Err("the browser build only runs on wasm32".into())
    };
    result
}

/// `{"tick": n, "hash": "<16 hex>", "checkpoint": null or "<16 hex>", "ended": null or {"kind", "id", "tick"},
/// "sleeping": false, "editing": false}`: the
/// running session's tick and state hash, the hash it had at the moment it reached `CHECKPOINT_TICK` (kept because
/// frames can run several ticks, so a page polling `status` may never see tick 3600 itself), and how the game ended, if
/// it has (see `EndWatch`). `editing` is true while the player types into a text field. Ticks are fixed-rate, so the checkpoint equals `pong_bot_hash(3600)` for a bot against bot
/// match however the frames were paced.
#[wasm_bindgen]
pub fn status() -> String {
    #[cfg(target_arch = "wasm32")]
    let json = player::status();
    #[cfg(not(target_arch = "wasm32"))]
    let json = status_json_with_sleep(0, "", None, None, false);
    json
}

/// The kinds of event that end a game: Lantern's `caught` and `escaped`, Pong's `win`, and `died` for a game that
/// ends when its player dies.
pub const END_EVENTS: &[&str] = &["caught", "escaped", "win", "died"];

/// How a game ended: the end event's kind and id, and the ticks the round took.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ended {
    pub kind: &'static str,
    pub id: u32,
    pub tick: u32,
}

/// Watches the events of each step for the game's end. The games restart when Space (player 1's start button) is
/// held after the end, so a step with start held while ended clears the end and begins a new round.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EndWatch {
    round_start: u32,
    ended: Option<Ended>,
}

impl EndWatch {
    /// Call after every step with its inputs, the events it emitted and the session's tick after it.
    pub fn after_step(&mut self, inputs: &Inputs, events: &[Event], tick: u32) {
        let start = inputs
            .players
            .iter()
            .any(|p| p.buttons & buttons::START != 0);
        if self.ended.is_some() && start {
            self.ended = None;
            self.round_start = tick;
        }
        if let Some(e) = events.iter().find(|e| END_EVENTS.contains(&e.kind)) {
            self.ended = Some(Ended {
                kind: e.kind,
                id: e.id,
                tick: tick.wrapping_sub(self.round_start),
            });
        }
    }

    pub fn ended(&self) -> Option<Ended> {
        self.ended
    }
}

/// An [`EndWatch`] that follows rewinds: it keeps the watch as it stood after each tick that changed it, so moving to
/// a tick shows the end as it stood there, and stepping on from a rewound tick drops the old future's changes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EndHistory {
    watch: EndWatch,
    changes: Vec<(u32, EndWatch)>,
}

impl EndHistory {
    /// As [`EndWatch::after_step`]; a step from a rewound tick first forgets what the old future changed.
    pub fn after_step(&mut self, inputs: &Inputs, events: &[Event], tick: u32) {
        while self.changes.last().is_some_and(|(t, _)| *t >= tick) {
            self.changes.pop();
        }
        let before = self.watch;
        self.watch.after_step(inputs, events, tick);
        if self.watch != before {
            self.changes.push((tick, self.watch));
        }
    }

    /// The session moved to `tick` without stepping (a rewind): the watch as it stood after that tick.
    pub fn at(&mut self, tick: u32) {
        let last = self.changes.iter().rev().find(|(t, _)| *t <= tick);
        self.watch = last.map_or_else(EndWatch::default, |(_, watch)| *watch);
    }

    pub fn ended(&self) -> Option<Ended> {
        self.watch.ended()
    }
}

/// The JSON text of `status`.
pub fn status_json_with_end(
    tick: u32,
    hash: &str,
    checkpoint: Option<&str>,
    ended: Option<Ended>,
) -> String {
    let base = status_json(tick, hash, checkpoint);
    let ended = ended.map_or("null".to_string(), |e| {
        format!(
            "{{\"kind\":\"{}\",\"id\":{},\"tick\":{}}}",
            e.kind, e.id, e.tick
        )
    });
    format!("{},\"ended\":{ended}}}", base.trim_end_matches('}'))
}

/// The JSON text of `status`, including whether sleep fast-forward is active.
pub fn status_json_with_sleep(
    tick: u32,
    hash: &str,
    checkpoint: Option<&str>,
    ended: Option<Ended>,
    sleeping: bool,
) -> String {
    let base = status_json_with_end(tick, hash, checkpoint, ended);
    let prefix = base.strip_suffix('}').unwrap_or(&base);
    format!("{prefix},\"sleeping\":{sleeping}}}")
}

/// `base` (`status`'s JSON) with `"editing"`: whether the player is typing into one of the game's text fields.
pub fn status_with_editing(base: &str, editing: bool) -> String {
    let prefix = base.strip_suffix('}').unwrap_or(base);
    format!("{prefix},\"editing\":{editing}}}")
}

/// The JSON text of `status` without the end.
pub fn status_json(tick: u32, hash: &str, checkpoint: Option<&str>) -> String {
    let checkpoint = checkpoint.map_or("null".to_string(), |c| format!("\"{c}\""));
    format!("{{\"tick\":{tick},\"hash\":\"{hash}\",\"checkpoint\":{checkpoint}}}")
}

/// The state hash of a Pong match between two bots after `ticks` ticks (seed 1), as 16 hex digits. This is the same
/// computation as `linterna game-run pong --ticks N --set /p1="bot" --set /p2="bot"`, so the browser must print
/// exactly what the desktop prints: the simulation is the same, bit for bit.
#[cfg(feature = "pong")]
#[wasm_bindgen]
pub fn pong_bot_hash(ticks: u32) -> String {
    let common = Common {
        sets: vec!["/p1=\"bot\"".into(), "/p2=\"bot\"".into()],
        ..Common::default()
    };
    match session_at::<pong::Pong>(include_str!("../../pong/pong.json"), &common, ticks) {
        Ok(session) => session.hash().to_hex(),
        Err(e) => format!("error: {e:#}"),
    }
}

/// The state hash of a Lantern run played by the bot after `ticks` ticks (seed 1), as 16 hex digits: the same as
/// `linterna game-run lantern --ticks N --set /bot=true`.
#[cfg(feature = "lantern")]
#[wasm_bindgen]
pub fn lantern_bot_hash(ticks: u32) -> String {
    let common = Common {
        sets: vec!["/bot=true".into()],
        ..Common::default()
    };
    let default = include_str!("../../lantern/lantern.json");
    match session_at::<lantern::Lantern>(default, &common, ticks) {
        Ok(session) => session.hash().to_hex(),
        Err(e) => format!("error: {e:#}"),
    }
}

pub(crate) fn replay_hash<G: game::Game>(replay_json: &str) -> Result<String, String> {
    let replay = game::replay::load_game_replay(replay_json).map_err(|e| e.to_string())?;
    match game::replay::verify::<G>(&replay) {
        Ok(None) => Ok(replay.hashes.last().cloned().unwrap_or_default()),
        Ok(Some(d)) => Err(format!("diverged at tick {}: {}", d.tick, d.what)),
        Err(e) => Err(e.to_string()),
    }
}

pub(crate) fn shell_save_hash<G: game::Game>(save_json: &str) -> Result<String, String> {
    let slot = game::SaveSlot::from_json(save_json).map_err(|e| e.to_string())?;
    let shell = game::Shell::<G>::load(slot).map_err(|e| e.to_string())?;
    let mut hasher = game::StateHasher::new();
    <game::Shell<G> as game::Game>::hash(&shell, &mut hasher);
    Ok(hasher.finish().to_hex())
}

/// Verifies a version 1 game replay for the named game and returns its final recorded hash.
pub fn verify_game_replay(game_name: &str, replay_json: &str) -> Result<String, String> {
    match game_name {
        #[cfg(feature = "pong")]
        "pong" => replay_hash::<pong::Pong>(replay_json),
        #[cfg(feature = "lantern")]
        "lantern" => replay_hash::<lantern::Lantern>(replay_json),
        other => match registry::registered(other) {
            Some(g) => (g.replay_hash)(replay_json),
            None => Err(registry::unknown(other)),
        },
    }
}

/// Verifies a Shell save for the named game and returns its hash.
pub fn verify_game_save(game_name: &str, save_json: &str) -> Result<String, String> {
    match game_name {
        #[cfg(feature = "pong")]
        "pong" => shell_save_hash::<pong::Pong>(save_json),
        #[cfg(feature = "lantern")]
        "lantern" => shell_save_hash::<lantern::Lantern>(save_json),
        other => match registry::registered(other) {
            Some(g) => (g.save_hash)(save_json),
            None => Err(registry::unknown(other)),
        },
    }
}

/// The browser form of [`verify_game_replay`], returning an `error: ` string on failure.
#[wasm_bindgen]
pub fn game_replay_hash(game_name: &str, replay_json: &str) -> String {
    verify_game_replay(game_name, replay_json).unwrap_or_else(|error| format!("error: {error}"))
}

/// The browser form of [`verify_game_save`], returning an `error: ` string on failure.
#[wasm_bindgen]
pub fn game_save_hash(game_name: &str, save_json: &str) -> String {
    verify_game_save(game_name, save_json).unwrap_or_else(|error| format!("error: {error}"))
}

/// The path a `file` moment link's run is fetched from, `""` for a link that carries its run, or `error: ...`.
#[wasm_bindgen]
pub fn moment_file(fragment: &str) -> String {
    match moment::moment_file(fragment) {
        Ok(path) => path.unwrap_or_default(),
        Err(e) => format!("error: {e}"),
    }
}

/// Opens and verifies a moment of the named game without playing it: `{"tick": n, "hash": "<16 hex>", "verdict":
/// "valid" or "invalid"}`, or `error: ...`. `file_text` is the fetched run of a `file` link, else empty.
#[wasm_bindgen]
pub fn moment_report(game_name: &str, fragment: &str, file_text: &str) -> String {
    let file = Some(file_text).filter(|t| !t.is_empty());
    match open_moment(game_name, fragment, file) {
        Ok(r) => format!(
            "{{\"tick\":{},\"hash\":\"{}\",\"verdict\":\"{}\"}}",
            r.tick, r.hash, r.verdict
        ),
        Err(e) => format!("error: {e}"),
    }
}

/// Whether F6 rewind and branch is in this build (a debug build, or the `rewind` feature), so a page can say so.
#[wasm_bindgen]
pub fn rewind_available() -> bool {
    runtime::rewind::AVAILABLE
}
