//! The generic game commands for any `Game`: play (windowed), run, state and capture.

use crate::bindings::ActionMap;
use crate::cli::{GameCaptureArgs, GameOpts, GameRunArgs, GameStateArgs, PlayArgs};
use crate::game_runner::PlayOptions;
use crate::overrides::apply_overrides;
use anyhow::Context;
use audio::{AudioBackend, AudioConfig, AudioPlayer, NullBackend};
use game::session::Session;
use game::{DrawList, Game, Inputs};
use render::capture::capture_game_clear;
use render::pipeline::clear_color;
use render::readback::RgbaImage;
use std::path::{Path, PathBuf};

/// Snapshot interval for headless sessions.
const SNAPSHOT_EVERY: u32 = 600;

#[derive(Clone, Debug)]
pub struct Common {
    pub config: Option<PathBuf>,
    pub sets: Vec<String>,
    pub seed: u32,
}

/// No config file, no overrides, seed 1 (the same defaults as the command line).
impl Default for Common {
    fn default() -> Common {
        Common {
            config: None,
            sets: Vec::new(),
            seed: 1,
        }
    }
}

impl From<GameOpts> for Common {
    fn from(o: GameOpts) -> Common {
        Common {
            config: o.config,
            sets: o.set,
            seed: o.seed,
        }
    }
}

pub enum GameCommand {
    Play {
        common: Common,
        bindings: Option<PathBuf>,
        audio: Option<PathBuf>,
        mute: bool,
        exit_after_frames: Option<u32>,
    },
    Run {
        common: Common,
        ticks: u32,
        record: Option<PathBuf>,
    },
    Capture {
        common: Common,
        tick: u32,
        out: PathBuf,
        size: [u32; 2],
    },
    State {
        common: Common,
        tick: u32,
    },
}

impl From<PlayArgs> for GameCommand {
    fn from(a: PlayArgs) -> GameCommand {
        GameCommand::Play {
            common: a.opts.into(),
            bindings: a.bindings,
            audio: a.audio,
            mute: a.mute,
            exit_after_frames: a.exit_after_frames,
        }
    }
}

impl From<GameRunArgs> for GameCommand {
    fn from(a: GameRunArgs) -> GameCommand {
        GameCommand::Run {
            common: a.opts.into(),
            ticks: a.ticks,
            record: a.record,
        }
    }
}

impl From<GameCaptureArgs> for GameCommand {
    fn from(a: GameCaptureArgs) -> GameCommand {
        GameCommand::Capture {
            common: a.opts.into(),
            tick: a.tick,
            out: a.out,
            size: a.size,
        }
    }
}

impl From<GameStateArgs> for GameCommand {
    fn from(a: GameStateArgs) -> GameCommand {
        GameCommand::State {
            common: a.opts.into(),
            tick: a.tick,
        }
    }
}

/// The config JSON: the file or the built-in default, with each `--set` applied and checked against the game's
/// config type as it goes, so a wrong type is reported against the pointer that caused it.
///
/// The base config is validated first, before any override. A type error in the base config is reported as serde
/// words it (`invalid type: ..., expected u32`) without the field name, because serde_json does not say which field;
/// errors raised by the game's own validation (`Game::init`) do name the field.
pub fn load_config<G: Game>(
    default_json: &str,
    common: &Common,
) -> anyhow::Result<serde_json::Value> {
    let text = match &common.config {
        Some(p) => {
            std::fs::read_to_string(p).with_context(|| format!("reading {}", p.display()))?
        }
        None => default_json.to_string(),
    };
    let mut config: serde_json::Value =
        serde_json::from_str(&text).context("the config is not valid JSON")?;
    serde_json::from_value::<G::Config>(config.clone())
        .context("the config does not match the game's schema")?;
    for set in &common.sets {
        apply_overrides(&mut config, std::slice::from_ref(set))?;
        serde_json::from_value::<G::Config>(config.clone())
            .map_err(|e| anyhow::anyhow!("--set {set}: {e}"))?;
    }
    Ok(config)
}

/// A session advanced `ticks` ticks with neutral inputs (bots play themselves; humans stand still).
pub fn session_at<G: Game>(
    default_json: &str,
    common: &Common,
    ticks: u32,
) -> anyhow::Result<Session<G>> {
    let config = load_config::<G>(default_json, common)?;
    let mut session = Session::<G>::from_json(config, common.seed, SNAPSHOT_EVERY)?;
    for _ in 0..ticks {
        session.step(&Inputs::default());
    }
    Ok(session)
}

/// Renders the session's current state offscreen at `size`.
pub fn capture_image<G: Game>(session: &Session<G>, size: [u32; 2]) -> anyhow::Result<RgbaImage> {
    let mut list = DrawList::default();
    G::draw(session.state(), &mut list);
    let clear = clear_color(G::background(session.state()));
    capture_game_clear(&list, &G::view(session.state()), size, clear)
}

pub type DefaultAudioBuilder =
    fn(Box<dyn AudioBackend>) -> anyhow::Result<AudioPlayer<Box<dyn AudioBackend>>>;

/// Builds the optional `AudioPlayer` for `play`, calling `open_backend` only when an audio config
/// exists (either `--audio` or `default_audio`), parses cleanly, and `--mute` is false.
pub fn build_play_audio(
    audio_path: Option<&Path>,
    default_audio: Option<DefaultAudioBuilder>,
    mute: bool,
    open_backend: impl FnOnce() -> Box<dyn AudioBackend>,
) -> anyhow::Result<Option<AudioPlayer<Box<dyn AudioBackend>>>> {
    let make_backend = || -> Box<dyn AudioBackend> {
        if mute {
            Box::new(NullBackend::silent())
        } else {
            open_backend()
        }
    };
    match (audio_path, default_audio) {
        (Some(path), _) => {
            let cfg = AudioConfig::from_file(path)
                .with_context(|| format!("reading audio config {}", path.display()))?;
            let dir = path.parent().unwrap_or_else(|| Path::new("."));
            let mut player = AudioPlayer::new(make_backend(), cfg);
            player.load_sounds_from_dir(dir)?;
            player.start_configured_music();
            Ok(Some(player))
        }
        (None, Some(build)) => Ok(Some(build(make_backend())?)),
        (None, None) => Ok(None),
    }
}

pub fn execute<G: Game>(
    default_json: &str,
    cmd: GameCommand,
) -> anyhow::Result<Option<serde_json::Value>> {
    execute_with_audio::<G>(default_json, cmd, None)
}

pub fn execute_with_audio<G: Game>(
    default_json: &str,
    cmd: GameCommand,
    default_audio: Option<DefaultAudioBuilder>,
) -> anyhow::Result<Option<serde_json::Value>> {
    let summary = |s: &Session<G>| serde_json::json!({"game": G::NAME, "tick": s.tick_index(), "hash": s.hash().to_hex()});
    Ok(Some(match cmd {
        GameCommand::Play {
            common,
            bindings,
            audio: audio_path,
            mute,
            exit_after_frames,
        } => {
            let session = session_at::<G>(default_json, &common, 0)?;
            let map = match &bindings {
                Some(p) => ActionMap::from_file(p)
                    .with_context(|| format!("reading bindings {}", p.display()))?,
                None => ActionMap::default(),
            };
            let player = build_play_audio(
                audio_path.as_deref(),
                default_audio,
                mute,
                audio::open_default_backend,
            )?;
            let opts = PlayOptions {
                exit_after_frames,
                bindings: map,
                audio: player,
            };
            crate::game_runner::play_with(session, opts)?;
            return Ok(None);
        }
        GameCommand::Run {
            common,
            ticks,
            record,
        } => {
            let session = session_at::<G>(default_json, &common, ticks)?;
            if let Some(path) = record {
                std::fs::write(&path, serde_json::to_string_pretty(&session.record())?)
                    .with_context(|| format!("writing {}", path.display()))?;
            }
            summary(&session)
        }
        GameCommand::Capture {
            common,
            tick,
            out,
            size,
        } => {
            let session = session_at::<G>(default_json, &common, tick)?;
            capture_image(&session, size)?.write_png(&out)?;
            let mut json = summary(&session);
            json["path"] = out.display().to_string().into();
            json
        }
        GameCommand::State { common, tick } => {
            session_at::<G>(default_json, &common, tick)?.state_json()?
        }
    }))
}
