#![forbid(unsafe_code)]
//! Linterna in the browser: the same game, the same simulation, drawn into a canvas with wgpu (WebGPU, or WebGL2 as
//! the fallback) on winit's web event loop.

#[cfg(target_arch = "wasm32")]
mod gfx;
pub mod input;
pub mod launch;
#[cfg(target_arch = "wasm32")]
mod player;
pub mod progress;
pub mod render_check;
pub mod screen;
pub mod settings;
pub mod text;
pub mod touch;

use game::{Event, Inputs, buttons};
use runtime::bindings::ActionMap;
#[cfg(any(
    feature = "pong",
    feature = "lantern",
    feature = "survival",
    feature = "playground",
    feature = "wickwood",
    feature = "juice",
    feature = "knockabout",
    feature = "teatime"
))]
use runtime::config::{Common, session_at};
use wasm_bindgen::prelude::wasm_bindgen;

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

/// Games that can be played in the browser: those this build has a feature for (every one by default).
pub const GAMES: &[&str] = &[
    #[cfg(feature = "pong")]
    "pong",
    #[cfg(feature = "lantern")]
    "lantern",
    #[cfg(feature = "survival")]
    "survival",
    #[cfg(feature = "playground")]
    "playground",
    #[cfg(feature = "wickwood")]
    "wickwood",
    #[cfg(feature = "juice")]
    "juice",
    #[cfg(feature = "knockabout")]
    "knockabout",
    #[cfg(feature = "teatime")]
    "teatime",
];

/// DOM gesture events attached directly to the canvas to resume Web Audio synchronously (Safari requirement).
pub const AUDIO_UNLOCK_EVENTS: &[&str] = &["pointerdown", "keydown"];

/// The tick whose state hash the demo page checks against the desktop value.
pub const CHECKPOINT_TICK: u32 = 3600;

/// The checkpoint tick for `game`: 600 for Lantern (the bot's seed 1 run is over by then), `CHECKPOINT_TICK` else.
pub fn checkpoint_tick(game: &str) -> u32 {
    match game {
        "lantern" => 600,
        _ => CHECKPOINT_TICK,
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

/// Wickwood's built-in default config.
#[cfg(feature = "wickwood")]
pub(crate) const WICKWOOD_CONFIG: &str = include_str!("../../wickwood/wickwood.json");
/// Juice lab's built-in default config: every effect off.
#[cfg(feature = "juice")]
pub(crate) const JUICE_CONFIG: &str = include_str!("../../samples/juice.json");
/// Knockabout's built-in default config: hit stop, shake, sparks and slow motion on the deciding knockout.
#[cfg(feature = "knockabout")]
pub(crate) const KNOCKABOUT_CONFIG: &str = include_str!("../../samples/knockabout.json");
/// Teatime's built-in default config.
#[cfg(feature = "teatime")]
pub(crate) const TEATIME_CONFIG: &str = include_str!("../../teatime/teatime.json");

/// The audio player for a game that has sounds (Pong, Wickwood, Knockabout and Teatime), built on `backend`; `None` for a
/// silent game.
pub fn game_audio_player<B: audio::AudioBackend>(
    game_name: &str,
    backend: B,
) -> Option<anyhow::Result<audio::AudioPlayer<B>>> {
    match game_name {
        #[cfg(feature = "pong")]
        "pong" => Some(pong::sounds::audio_player(backend)),
        #[cfg(feature = "wickwood")]
        "wickwood" => Some(wickwood::sounds::sounds().player(backend)),
        #[cfg(feature = "knockabout")]
        "knockabout" => Some(samples::brawl::sounds::sounds().player(backend)),
        #[cfg(feature = "teatime")]
        "teatime" => Some(teatime::sounds::sounds().player(backend)),
        _ => {
            let _ = backend;
            None
        }
    }
}

#[cfg(any(
    feature = "pong",
    feature = "lantern",
    feature = "survival",
    feature = "playground",
    feature = "wickwood",
    feature = "juice",
    feature = "knockabout",
    feature = "teatime"
))]
fn validate_restart<G: game::Game>(default_json: &str, sets: &[String]) -> Result<(), String> {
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
    let _ = sets;
    match game_name {
        #[cfg(feature = "pong")]
        "pong" => validate_restart::<pong::Pong>(include_str!("../../pong/pong.json"), sets),
        #[cfg(feature = "lantern")]
        "lantern" => {
            validate_restart::<lantern::Lantern>(include_str!("../../lantern/lantern.json"), sets)
        }
        #[cfg(feature = "survival")]
        "survival" => validate_restart::<game::Shell<survival::SurvivalRun>>(
            include_str!("../../survival/survival.json"),
            sets,
        ),
        #[cfg(feature = "playground")]
        "playground" => validate_restart::<playground::Playground>(
            include_str!("../../playground/playground.json"),
            sets,
        ),
        #[cfg(feature = "wickwood")]
        "wickwood" => validate_restart::<wickwood::Wickwood>(WICKWOOD_CONFIG, sets),
        #[cfg(feature = "juice")]
        "juice" => validate_restart::<samples::juice::JuiceLab>(JUICE_CONFIG, sets),
        #[cfg(feature = "knockabout")]
        "knockabout" => validate_restart::<samples::brawl::Knockabout>(KNOCKABOUT_CONFIG, sets),
        #[cfg(feature = "teatime")]
        "teatime" => validate_restart::<teatime::Teatime>(TEATIME_CONFIG, sets),
        other => Err(format!(
            "unknown game {other:?}; valid games: {}",
            GAMES.join(", ")
        )),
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

/// `{"tick": n, "hash": "<16 hex>", "checkpoint": null or "<16 hex>", "ended": null or {"kind", "id", "tick"}}`: the
/// running session's tick and state hash, the hash it had at the moment it reached `CHECKPOINT_TICK` (kept because
/// frames can run several ticks, so a page polling `status` may never see tick 3600 itself), and how the game ended, if
/// it has (see `EndWatch`). Ticks are fixed-rate, so the checkpoint equals `pong_bot_hash(3600)` for a bot against bot
/// match however the frames were paced.
#[wasm_bindgen]
pub fn status() -> String {
    #[cfg(target_arch = "wasm32")]
    let json = player::status();
    #[cfg(not(target_arch = "wasm32"))]
    let json = status_json_with_sleep(0, "", None, None, false);
    json
}

/// The kinds of event that end a game: Lantern's `caught` and `escaped`, Pong's `win`, Survival's `died`.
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

#[cfg(any(
    feature = "pong",
    feature = "lantern",
    feature = "survival",
    feature = "wickwood"
))]
fn replay_hash<G: game::Game>(replay_json: &str) -> Result<String, String> {
    let replay = game::replay::load_game_replay(replay_json).map_err(|e| e.to_string())?;
    match game::replay::verify::<G>(&replay) {
        Ok(None) => Ok(replay.hashes.last().cloned().unwrap_or_default()),
        Ok(Some(d)) => Err(format!("diverged at tick {}: {}", d.tick, d.what)),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(any(
    feature = "pong",
    feature = "lantern",
    feature = "survival",
    feature = "wickwood"
))]
fn shell_save_hash<G: game::Game>(save_json: &str) -> Result<String, String> {
    let slot = game::SaveSlot::from_json(save_json).map_err(|e| e.to_string())?;
    let shell = game::Shell::<G>::load(slot).map_err(|e| e.to_string())?;
    let mut hasher = game::StateHasher::new();
    <game::Shell<G> as game::Game>::hash(&shell, &mut hasher);
    Ok(hasher.finish().to_hex())
}

/// Verifies a version 1 game replay for the named game and returns its final recorded hash.
pub fn verify_game_replay(game_name: &str, replay_json: &str) -> Result<String, String> {
    let _ = replay_json;
    match game_name {
        #[cfg(feature = "pong")]
        "pong" => replay_hash::<pong::Pong>(replay_json),
        #[cfg(feature = "lantern")]
        "lantern" => replay_hash::<lantern::Lantern>(replay_json),
        #[cfg(feature = "survival")]
        "survival" => replay_hash::<survival::SurvivalRun>(replay_json),
        #[cfg(feature = "wickwood")]
        "wickwood" => replay_hash::<wickwood::Wickwood>(replay_json),
        other => Err(format!(
            "unknown game {other:?}; valid games: {}",
            GAMES.join(", ")
        )),
    }
}

/// Verifies a Shell save for the named game and returns its hash.
pub fn verify_game_save(game_name: &str, save_json: &str) -> Result<String, String> {
    let _ = save_json;
    match game_name {
        #[cfg(feature = "pong")]
        "pong" => shell_save_hash::<pong::Pong>(save_json),
        #[cfg(feature = "lantern")]
        "lantern" => shell_save_hash::<lantern::Lantern>(save_json),
        #[cfg(feature = "survival")]
        "survival" => shell_save_hash::<survival::SurvivalRun>(save_json),
        #[cfg(feature = "wickwood")]
        "wickwood" => shell_save_hash::<wickwood::Wickwood>(save_json),
        other => Err(format!(
            "unknown game {other:?}; valid games: {}",
            GAMES.join(", ")
        )),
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

/// Verifies a bare `SurvivalRun` replay and returns its final state hash as 16 hex digits.
#[cfg(feature = "survival")]
pub fn verify_survival_replay(replay: &game::replay::GameReplay) -> Result<String, String> {
    match game::replay::verify::<survival::SurvivalRun>(replay) {
        Ok(None) => Ok(replay.hashes.last().cloned().unwrap_or_default()),
        Ok(Some(d)) => Err(format!("diverged at tick {}: {}", d.tick, d.what)),
        Err(e) => Err(e.to_string()),
    }
}

/// Verifies a `SurvivalRun` replay JSON string in the browser build and returns its final hash.
#[cfg(feature = "survival")]
#[wasm_bindgen]
pub fn survival_replay_hash(replay_json: &str) -> String {
    let replay = match game::replay::load_game_replay(replay_json) {
        Ok(replay) => replay,
        Err(e) => return format!("error: {e}"),
    };
    match verify_survival_replay(&replay) {
        Ok(hash) => hash,
        Err(e) => format!("error: {e}"),
    }
}

/// Replays a `Shell<SurvivalRun>` `SaveSlot` JSON string in the browser build and returns its verified hash.
#[cfg(feature = "survival")]
#[wasm_bindgen]
pub fn survival_save_hash(save_json: &str) -> String {
    let slot = match game::SaveSlot::from_json(save_json) {
        Ok(slot) => slot,
        Err(e) => return format!("error: {e}"),
    };
    match game::Shell::<survival::SurvivalRun>::load(slot) {
        Ok(shell) => {
            let mut hasher = game::StateHasher::new();
            <game::Shell<survival::SurvivalRun> as game::Game>::hash(&shell, &mut hasher);
            hasher.finish().to_hex()
        }
        Err(e) => format!("error: {e}"),
    }
}
