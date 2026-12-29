//! The generic game commands for any `Game`: play (windowed), run, state and capture.

use crate::bindings::ActionMap;
use crate::cli::{GameCaptureArgs, GameOpts, GameRunArgs, GameStateArgs, PlayArgs};
use crate::game_runner::{PlayOptions, apply_shell_settings};
use anyhow::Context;
use audio::{AudioBackend, AudioConfig, AudioPlayer, NullBackend};
use game::save::SaveGame;
use game::session::Session;
use game::{Game, Settings, Shell};
use render::readback::RgbaImage;
use runtime::config::SNAPSHOT_EVERY;
pub use runtime::config::{Common, load_config, session_at};
use runtime::saves::{SaveFolder, SaveSlots};
use std::path::{Path, PathBuf};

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
        shell: bool,
        save_slot: Option<String>,
        replay: Option<PathBuf>,
        speed: u32,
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

/// Converts the game command options without the CLI recording path. Use
/// [`crate::Catalog::play`] to run all the parsed options.
impl From<PlayArgs> for GameCommand {
    fn from(a: PlayArgs) -> GameCommand {
        GameCommand::Play {
            common: a.opts.into(),
            bindings: a.bindings,
            audio: a.audio,
            mute: a.mute,
            shell: a.shell,
            save_slot: a.save_slot,
            replay: a.replay,
            speed: a.speed,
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
            size: a.size.unwrap_or(DEFAULT_SIZE),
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

/// `GameCommand::Capture`'s size meaning the game's own (`screenshot::size_for`): `game-capture` without `--size`.
/// No image is zero pixels, so it never names a real size.
pub const DEFAULT_SIZE: [u32; 2] = [0, 0];

/// Renders the session's current state offscreen at `size`.
pub fn capture_image<G: Game>(session: &Session<G>, size: [u32; 2]) -> anyhow::Result<RgbaImage> {
    Ok(capture_described(session, size)?.0)
}

/// `capture_image`, with `describe_plan` of the game's plan and what drawing it reported when the plan is not
/// default.
pub fn capture_described<G: Game>(
    session: &Session<G>,
    size: [u32; 2],
) -> anyhow::Result<(RgbaImage, Option<String>)> {
    runtime::screenshot::Screenshots::for_game::<G>(None)?.described(session, size)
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
    build_play_audio_with_settings(audio_path, default_audio, mute, None, open_backend)
}

/// If a shell supplies volumes, applies them before starting music from an explicit audio config.
pub fn build_play_audio_with_settings(
    audio_path: Option<&Path>,
    default_audio: Option<DefaultAudioBuilder>,
    mute: bool,
    settings: Option<Settings>,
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
            if let Some(settings) = settings {
                apply_shell_settings(&mut player, settings);
            }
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
    execute_with_audio_and_recording::<G>(default_json, cmd, default_audio, None)
}

pub(crate) fn execute_with_audio_and_recording<G: Game>(
    default_json: &str,
    cmd: GameCommand,
    default_audio: Option<DefaultAudioBuilder>,
    record: Option<&Path>,
) -> anyhow::Result<Option<serde_json::Value>> {
    execute_command(default_json, cmd, default_audio, record, play_live::<G>)
}

pub(crate) fn execute_with_progress_saves<G: SaveGame + 'static>(
    default_json: &str,
    cmd: GameCommand,
    default_audio: Option<DefaultAudioBuilder>,
    record: Option<&Path>,
) -> anyhow::Result<Option<serde_json::Value>> {
    execute_command(
        default_json,
        cmd,
        default_audio,
        record,
        |session: Session<G>, opts, record| {
            if record.is_some() {
                return play_live(session, opts, record);
            }
            let folder = SaveFolder::on_device(G::NAME).with_context(|| {
                format!("no platform data folder for {}'s progress saves", G::NAME)
            })?;
            let saves = runtime::game_saves::hook::<G, _>(folder);
            crate::game_runner::play_with_saves(session, opts, Some(saves))
        },
    )
}

fn play_live<G: Game>(
    session: Session<G>,
    opts: PlayOptions,
    record: Option<&Path>,
) -> anyhow::Result<()> {
    let session = crate::game_runner::play_to_end(session, opts)?;
    if let Some(path) = record {
        write_window_replay(path, &session)?;
    }
    Ok(())
}

fn execute_command<G: Game>(
    default_json: &str,
    cmd: GameCommand,
    default_audio: Option<DefaultAudioBuilder>,
    record: Option<&Path>,
    run_live: impl FnOnce(Session<G>, PlayOptions, Option<&Path>) -> anyhow::Result<()>,
) -> anyhow::Result<Option<serde_json::Value>> {
    let summary = |s: &Session<G>| serde_json::json!({"game": G::NAME, "tick": s.tick_index(), "hash": s.hash().to_hex()});
    Ok(Some(match cmd {
        GameCommand::Play {
            common,
            bindings,
            audio: audio_path,
            mute,
            shell,
            save_slot,
            replay,
            speed,
            exit_after_frames,
        } => {
            anyhow::ensure!(
                record.is_none() || (!shell && replay.is_none()),
                "--record requires live play without --shell or --replay"
            );
            let play_options = |settings| -> anyhow::Result<PlayOptions> {
                let map = match &bindings {
                    Some(p) => ActionMap::from_file(p)
                        .with_context(|| format!("reading bindings {}", p.display()))?,
                    None => ActionMap::default(),
                };
                let player = build_play_audio_with_settings(
                    audio_path.as_deref(),
                    default_audio,
                    mute,
                    settings,
                    audio::open_default_backend,
                )?;
                Ok(PlayOptions {
                    exit_after_frames,
                    bindings: map,
                    replay: None,
                    watch_config: None,
                    shader_watch: None,
                    #[cfg(not(any(
                        target_arch = "wasm32",
                        target_os = "ios",
                        target_os = "android"
                    )))]
                    asset_watch: None,
                    #[cfg(not(any(
                        target_arch = "wasm32",
                        target_os = "ios",
                        target_os = "android"
                    )))]
                    tools: None,
                    quality: None,
                    bug_reports: Some(runtime::bug_report::DEFAULT_DIR.into()),
                    debug_overlay: false,
                    captions: false,
                    screen_reader: true,
                    announcements: Vec::new(),
                    progress: Some(SaveSlots::next_to_config(common.config.as_deref())),
                    audio: player,
                    ui: None,
                    launch: None,
                    services: None,
                    videos: None,
                    speed_test: None,
                })
            };
            if shell {
                runtime::game_runner::shell_screen_check::<G>().map_err(anyhow::Error::msg)?;
                let slots = SaveSlots::next_to_config(common.config.as_deref());
                let saved = match save_slot.as_deref() {
                    Some(name) => slots.read(name)?,
                    None => None,
                };
                let session = match saved {
                    Some(slot) => Shell::<G>::load_session(slot, SNAPSHOT_EVERY)?,
                    None => session_at::<Shell<G>>(default_json, &common, 0)?,
                };
                let opts = play_options(Some(session.state().settings()))?;
                let session = crate::game_runner::play_shell(session, opts)?;
                if let Some(name) = save_slot {
                    slots.write(&name, &session.state().save())?;
                }
            } else if let Some(path) = replay {
                let text = std::fs::read_to_string(&path)
                    .with_context(|| format!("reading {}", path.display()))?;
                let (session, inputs) = replay_playback::<G>(&text, speed)?;
                let mut opts = play_options(None)?;
                opts.replay = Some(inputs);
                crate::game_runner::play_with(session, opts)?;
            } else {
                let session = session_at::<G>(default_json, &common, 0)?;
                let mut opts = play_options(None)?;
                opts.launch = play_driver::<G>(&common, PlayMode::Live);
                opts.watch_config = Some(runtime::config::ConfigWatch::new(
                    default_json,
                    common.clone(),
                ));
                run_live(session, opts, record)?;
            }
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
            let size = match size {
                DEFAULT_SIZE => runtime::screenshot::size_for(G::SCREEN),
                size => size,
            };
            let session = session_at::<G>(default_json, &common, tick)?;
            let (image, plan) = capture_described(&session, size)?;
            image.write_png(&out)?;
            let mut json = summary(&session);
            json["path"] = out.display().to_string().into();
            if let Some(plan) = plan {
                json["plan"] = plan.into();
            }
            json
        }
        GameCommand::State { common, tick } => {
            session_at::<G>(default_json, &common, tick)?.state_json()?
        }
    }))
}

/// How `play` runs a game, which decides whether it opens the game's profile (E4 rule 9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayMode {
    /// Live play from the config.
    Live,
    /// Playing a replay's inputs back: never opens, sets aside or writes the profile.
    Replay,
    /// Under the shell, which carries no launch context (contract decision 9).
    Shell,
}

/// The launch driver `play` gives `G`: on live play only, for a game with `Game::LAUNCH_CONTEXT`, its profile in the
/// saves folder beside the config and a fixed seed (`--seed`, so a development tool's runs reproduce).
pub fn play_driver<G: Game>(
    common: &Common,
    mode: PlayMode,
) -> Option<runtime::launch::LaunchDriver<runtime::launch::SlotProfile, runtime::launch::DeviceClock>>
{
    if mode != PlayMode::Live {
        return None;
    }
    runtime::launch::window_driver::<G>(
        Some(SaveSlots::next_to_config(common.config.as_deref())),
        game::launch::Capabilities::none(),
        runtime::launch::SeedPolicy::Fixed(common.seed),
    )
}

/// The session a replay starts from (its game, config and seed) and its inputs to play back at `speed` (F-87).
pub fn replay_playback<G: Game>(
    json: &str,
    speed: u32,
) -> anyhow::Result<(Session<G>, runtime::game_runner::ReplayInputs)> {
    let replay = game::replay::load_game_replay(json)?;
    anyhow::ensure!(
        replay.game == G::NAME,
        "the replay is of {:?}, not {:?}",
        replay.game,
        G::NAME
    );
    // The replay's config, seed and launch context (E4), its version checked.
    let session = Session::<G>::from_replay(&replay, SNAPSHOT_EVERY)?;
    let inputs = runtime::game_runner::ReplayInputs {
        inputs: replay.inputs,
        speed,
    };
    Ok((session, inputs))
}

/// Writes `session`'s replay, up to the tick it is at, as `play --record` does when the window closes. A session that
/// has no replay from its first tick is an error, and leaves the file at `path` as it was.
pub fn write_window_replay<G: Game>(path: &Path, session: &Session<G>) -> anyhow::Result<()> {
    let bundle = game::repro::BugBundle::of(session, None).context("recording window replay")?;
    crate::file_output::write_atomic(path, &serde_json::to_vec(&bundle.replay)?)
}
