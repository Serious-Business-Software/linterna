//! The engine: open sessions over registered games and run commands against them.
//!
//! File paths: an engine from `Engine::new` reads and writes wherever its (trusted, Rust) caller says. One from
//! `Engine::with_root`, which `linterna repl` and `linterna mcp` always use, resolves every command path against its
//! root and refuses anything outside it (`ErrorCode::Path`), captures included. For every engine, a capture with no
//! directory goes to `.linterna/captures` (under the root, or the current directory without one), capture
//! directories are created owner-only, `save` writes only `.json` files and never overwrites a file that is not a
//! game replay, new files are written through a `create_new` temporary file and a rename, and a replay that does
//! not parse is reported by path, line and column, never by its contents.

mod branch;
pub mod goals;
mod query;
mod repro;
mod tool;
pub mod walk;

use game::DrawList;
use game::content::Mismatch;
use game::render::ShaderSource;
use game::replay::{GAME_REPLAY_LAUNCH_VERSION, GAME_REPLAY_VERSION, GameReplay};
use game::session::SessionError;
use render::capture::{Capturer, describe, describe_plan};
use render::compose::GameFrame;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::files::{CAPTURE_DIR, FileRoot, prepare_capture_dir, write_new, write_replay};
use crate::overrides::apply_overrides;
use crate::pointer::lookup;
use crate::spatial3d::{
    CaptureCamera3d, CapturePassArg, check_session_3d, inspect_session_3d, render_capture_3d,
};
use crate::{
    AgentError, BotInfo, Command, DynSession, ErrorCode, GameEntry, GameInfo, MAX_SEEK_TICK,
    MAX_SESSIONS, MAX_STEP_TICKS, Registry, Response, StepInputs, UiRejected,
};

/// How often, in ticks, a long `step` reports progress (it also reports at the end).
pub const REPORT_EVERY: u32 = 1_000;

/// Progress and cancellation for long commands.
pub trait Progress {
    /// Called at most every `REPORT_EVERY` ticks and once at the end.
    fn report(&self, done: u32, total: u32);
    /// Checked before each tick; `true` stops the command at the tick reached.
    fn cancelled(&self) -> bool;
}

/// Never reports and is never cancelled.
pub struct NoProgress;

impl Progress for NoProgress {
    fn report(&self, _done: u32, _total: u32) {}
    fn cancelled(&self) -> bool {
        false
    }
}

fn error(code: ErrorCode, message: String) -> AgentError {
    AgentError {
        code,
        message,
        valid: Vec::new(),
    }
}

/// The registered games and the sessions open on them. Session ids are `s1`, `s2`, ... and never reused.
pub struct Engine {
    registry: Registry,
    sessions: Vec<(String, Box<dyn DynSession>)>,
    next_id: u64,
    /// The headless GPU, opened by the first capture and kept for the rest.
    capturer: Option<Capturer>,
    /// The sources installed in the shared capturer. A new capturer starts with none.
    capture_shaders: &'static [ShaderSource],
    /// Where command paths may point; `None` for an engine whose caller is trusted.
    files: Option<FileRoot>,
    /// The provenance of the goals reports it writes, from the game's type path and the root.
    goals_source: fn(&str, &Path) -> ::goals::report::Source,
    /// Unix time, for the `tool` command alone.
    unix_time: Box<dyn Fn() -> Duration + Send>,
}

impl Engine {
    pub fn new(registry: Registry) -> Engine {
        Engine {
            registry,
            sessions: Vec::new(),
            next_id: 1,
            capturer: None,
            capture_shaders: &[],
            files: None,
            goals_source: goals::unknown_source,
            unix_time: Box::new(tool::unix_time),
        }
    }

    /// An engine whose command paths must all resolve inside `root`.
    pub fn with_root(registry: Registry, root: &Path) -> Result<Engine, AgentError> {
        let files = FileRoot::new(root)?;
        Ok(Engine {
            files: Some(files),
            ..Engine::new(registry)
        })
    }

    /// The engine with `source` giving its goals reports' provenance (rule 27: the app passes its `git` provenance).
    pub fn with_goals_source(self, source: fn(&str, &Path) -> ::goals::report::Source) -> Engine {
        Engine {
            goals_source: source,
            ..self
        }
    }

    /// The engine with `clock` giving the Unix time that tells the `tool` command which windows are live, for tests.
    pub fn with_unix_time(self, clock: impl Fn() -> Duration + Send + 'static) -> Engine {
        Engine {
            unix_time: Box::new(clock),
            ..self
        }
    }

    /// `path` as the engine will use it: checked against the file root, or made absolute when there is none.
    fn resolve(&self, path: &Path) -> Result<PathBuf, AgentError> {
        match &self.files {
            Some(files) => files.resolve(path),
            None => std::path::absolute(path).map_err(|e| io_error("resolve", path, &e)),
        }
    }

    /// Whether a capture has opened the headless GPU yet.
    pub fn has_gpu(&self) -> bool {
        self.capturer.is_some()
    }

    /// The open session `id`, or `UnknownSession` listing the open ids.
    pub fn session(&self, id: &str) -> Result<&dyn DynSession, AgentError> {
        let i = self.index_of(id)?;
        Ok(self.sessions[i].1.as_ref())
    }

    fn index_of(&self, id: &str) -> Result<usize, AgentError> {
        self.sessions
            .iter()
            .position(|(s, _)| s == id)
            .ok_or_else(|| AgentError {
                code: ErrorCode::UnknownSession,
                message: format!("unknown session {id:?}"),
                valid: self.sessions.iter().map(|(s, _)| s.clone()).collect(),
            })
    }

    fn session_mut(&mut self, id: &str) -> Result<&mut dyn DynSession, AgentError> {
        let i = self.index_of(id)?;
        Ok(self.sessions[i].1.as_mut())
    }

    pub fn execute(
        &mut self,
        cmd: Command,
        progress: &dyn Progress,
    ) -> Result<Response, AgentError> {
        match cmd {
            Command::Games => Ok(Response::Games {
                games: self
                    .registry
                    .entries
                    .iter()
                    .map(|e| GameInfo {
                        name: e.name.to_string(),
                        tick_rate: e.tick_rate,
                        description: e.description.to_string(),
                        bots: e
                            .bots
                            .iter()
                            .map(|b| BotInfo {
                                name: b.bot.to_string(),
                                about: b.about.to_string(),
                            })
                            .collect(),
                    })
                    .collect(),
            }),
            Command::Schema { game } => {
                let entry = self.registry.get(&game)?;
                Ok(Response::Schema {
                    schema: (entry.schema)(),
                    default_config: default_config(entry)?,
                })
            }
            Command::Open {
                game,
                seed,
                config,
                sets,
            } => {
                self.room_for_session()?;
                self.open(&game, seed, config, &sets)
            }
            Command::Step {
                session,
                ticks,
                inputs,
            } => self.step(&session, ticks, &inputs, &[], None, progress),
            Command::StepNavigate {
                session,
                ticks,
                inputs,
                navigate,
                max_events,
            } => self.step(&session, ticks, &inputs, &navigate, max_events, progress),
            Command::Ui { session, env } => {
                crate::widgets::describe(self.session(&session)?, env.as_ref())
            }
            Command::Tool { action, args } => self.tool(action, args),
            Command::Seek { session, tick } => {
                self.index_of(&session)?;
                if tick > MAX_SEEK_TICK {
                    let message = format!("seek to tick {tick} is over the limit {MAX_SEEK_TICK}");
                    return Err(error(ErrorCode::Limit, message));
                }
                let hash = self.session_mut(&session)?.seek_with(tick, progress)?;
                Ok(Response::Tick {
                    tick,
                    hash: hash.to_hex(),
                })
            }
            Command::State { session, pointer } => {
                let s = self.session(&session)?;
                let value = s.state_json()?;
                let value = match pointer {
                    Some(p) => lookup(&value, &p)?.clone(),
                    None => value,
                };
                Ok(Response::State {
                    tick: s.tick(),
                    value,
                })
            }
            Command::Hash { session } => {
                let s = self.session(&session)?;
                Ok(Response::Tick {
                    tick: s.tick(),
                    hash: s.hash().to_hex(),
                })
            }
            Command::Close { session } => {
                let i = self.index_of(&session)?;
                self.sessions.remove(i);
                Ok(Response::Closed)
            }
            Command::Fork { session } => {
                self.room_for_session()?;
                let fork = self.session(&session)?.fork();
                let response = Response::Opened {
                    session: String::new(),
                    tick: fork.tick(),
                    hash: fork.hash().to_hex(),
                };
                Ok(self.adopt(fork, response))
            }
            Command::Save { session, path } => self.save(&session, &path, false),
            Command::SaveCompact { session, path } => self.save(&session, &path, true),
            Command::Load { path, tick } => self.load(&path, tick, progress),
            Command::Verify { path } => self.verify(&path, progress),
            Command::Query {
                path,
                questions,
                from,
                to,
            } => self.query(&path, &questions, from, to, progress),
            Command::Branch {
                path,
                session,
                sets,
                at,
                inputs,
                ticks,
                until,
                diff_at,
                watch,
                ignore,
                ignore_initial,
                keep,
            } => {
                let spec = crate::branch::BranchSpec {
                    sets,
                    at,
                    inputs,
                    ticks,
                    until,
                    diff_at,
                    watch,
                    ignore,
                    ignore_initial,
                };
                self.branch(path.as_deref(), session.as_deref(), &spec, keep, progress)
            }
            Command::Repro {
                path,
                tests,
                expect,
            } => self.repro(&path, tests, expect.as_deref()),
            Command::Capture { session, dir, size } => {
                self.capture(&session, dir, size, None, None)
            }
            Command::Capture3d {
                session,
                dir,
                size,
                camera_3d,
                pass,
            } => self.capture(&session, dir, size, camera_3d, pass),
            Command::Inspect3d {
                session,
                size,
                camera_3d,
                pixels,
                targets,
            } => {
                let i = self.index_of(&session)?;
                inspect_session_3d(
                    &mut self.capturer,
                    self.sessions[i].1.as_ref(),
                    size,
                    camera_3d.as_ref(),
                    &pixels,
                    &targets,
                )
            }
            Command::SpatialCheck { session, checks } => {
                let i = self.index_of(&session)?;
                let r = check_session_3d(self.sessions[i].1.as_ref(), &checks)?;
                Ok(Response::SpatialChecked {
                    tick: r.tick,
                    has_3d: r.has_3d,
                    ok: r.ok,
                    findings: r.findings,
                })
            }
            Command::Goals {
                action,
                path,
                goals,
            } => self.goals(action, path.as_deref(), goals),
        }
    }

    /// Renders the session's current frame to `<dir>/<session>-t<tick>.png` (`dir` defaults to `.linterna/captures`)
    /// and describes what was drawn.
    fn capture(
        &mut self,
        id: &str,
        dir: Option<PathBuf>,
        size: [u32; 2],
        camera_3d: Option<CaptureCamera3d>,
        pass: Option<CapturePassArg>,
    ) -> Result<Response, AgentError> {
        let i = self.index_of(id)?;
        let dir = dir.unwrap_or_else(|| PathBuf::from(CAPTURE_DIR));
        let path = self.resolve(&dir.join(format!("{id}-t{}.png", self.sessions[i].1.tick())))?;
        let s = self.sessions[i].1.as_ref();
        let wants_3d = if camera_3d.is_some() || pass.is_some() {
            true
        } else {
            let mut d3 = game::d3::DrawList3d::new();
            s.draw_3d(&mut d3);
            !d3.items().is_empty() || !d3.cameras().is_empty()
        };
        let capturer = match &mut self.capturer {
            Some(c) => c,
            None => self
                .capturer
                .insert(Capturer::new().map_err(capture_error)?),
        };
        if wants_3d && size.contains(&0) {
            return Err(error(
                ErrorCode::Capture,
                "capture size must be non-zero".into(),
            ));
        }
        let shaders = s.shaders();
        if pass.is_none_or(|p| p == CapturePassArg::Color) && self.capture_shaders != shaders {
            capturer.check_capture_size(size).map_err(capture_error)?;
            capturer.composer().shaders_mut().replace_sources(shaders);
            self.capture_shaders = shaders;
        }
        let (image, description) = if wants_3d {
            render_capture_3d(capturer, s, size, camera_3d.as_ref(), pass)?
        } else {
            let mut draw = DrawList::default();
            s.draw(&mut draw);
            // The widgets as every capture draws them: settled, with the default theme (UI contract, Fixed rule 17).
            ui::draw_capture_on(&s.ui_tree(), &s.view(), s.screen(), &mut draw);
            let mut plan = game::RenderPlan::default();
            s.render(&mut plan);
            let (view, background, ambient) = (s.view(), s.background(), s.ambient());
            let frame = GameFrame::still(
                &draw,
                &plan,
                view,
                background,
                ambient,
                s.tick(),
                s.tick_rate(),
            );
            capturer.set_screen(game::ScreenSetup {
                screen: s.screen(),
                ..game::ScreenSetup::default()
            });
            let (image, report) = capturer
                .capture_frame(&frame, size)
                .map_err(capture_error)?;
            // A plan's summary follows only when the game has one, so existing descriptions are unchanged.
            let mut description = describe(&draw);
            if !plan.is_default() {
                description = format!("{description}\n{}", describe_plan(&plan, &report));
            }
            (image, description)
        };
        let png = image.png_bytes().map_err(capture_error)?;
        prepare_capture_dir(path.parent().unwrap_or(Path::new(".")))?;
        write_new(&path, &png)?;
        Ok(Response::Captured {
            path,
            size,
            description,
        })
    }

    /// Refuses a new session when [`MAX_SESSIONS`] are already open, so repeated `open` or `fork` cannot use up memory.
    pub(crate) fn room_for_session(&self) -> Result<(), AgentError> {
        if self.sessions.len() >= MAX_SESSIONS {
            let message = format!(
                "{} sessions are open, which is the limit of {MAX_SESSIONS}; close one first",
                self.sessions.len()
            );
            return Err(error(ErrorCode::Limit, message));
        }
        Ok(())
    }

    /// Stores `session` under a fresh id and returns `response` with that id filled in.
    fn adopt(&mut self, session: Box<dyn DynSession>, mut response: Response) -> Response {
        let id = format!("s{}", self.next_id);
        self.next_id += 1;
        match &mut response {
            Response::Opened { session: slot, .. } => slot.clone_from(&id),
            Response::Branched { session: slot, .. } => *slot = Some(id.clone()),
            _ => {}
        }
        self.sessions.push((id, session));
        response
    }

    /// The registered game a replay was recorded on, or `Replay` naming the games that are registered.
    fn replay_entry(&self, replay: &GameReplay) -> Result<&GameEntry, AgentError> {
        self.registry.get(&replay.game).map_err(|e| AgentError {
            code: ErrorCode::Replay,
            message: format!(
                "the replay is for a game that is not registered: {}",
                e.message
            ),
            ..e
        })
    }

    /// Writes a session's replay to `path` as pretty-printed JSON or, when `compact` is set, compact single-line JSON.
    fn save(&self, session: &str, path: &Path, compact: bool) -> Result<Response, AgentError> {
        let replay = self.session(session)?.record();
        let json = if compact {
            serde_json::to_string(&replay)
        } else {
            serde_json::to_string_pretty(&replay)
        }
        .map_err(|e| error(ErrorCode::Replay, e.to_string()))?;
        let path = self.resolve(path)?;
        write_replay(&path, &json)?;
        Ok(Response::Saved {
            path,
            ticks: replay.inputs.len() as u32,
        })
    }

    /// Replays up to `tick` (the end when `None`), checking hashes and events before adopting the session.
    /// A cancel keeps the session at the last verified state tick and names it in the error.
    fn load(
        &mut self,
        path: &Path,
        tick: Option<u32>,
        progress: &dyn Progress,
    ) -> Result<Response, AgentError> {
        self.room_for_session()?;
        let replay = read_replay(&self.resolve(path)?)?;
        supported(&replay)?;
        let entry = self.replay_entry(&replay)?;
        let total = replay.inputs.len();
        let target = tick.map_or(total, |t| t as usize);
        if target > MAX_STEP_TICKS as usize {
            let message = format!("load to tick {target} is over the limit of {MAX_STEP_TICKS}");
            return Err(error(ErrorCode::Limit, message));
        }
        if target > total {
            let message = format!("tick {target} is past the end of the replay at tick {total}");
            return Err(error(ErrorCode::Replay, message));
        }
        walk::check_lengths(&replay)?;
        let hashes = walk::parse_hashes(&replay.hashes[..target])?;
        let mut session = open_replay(entry, &replay)?;
        let mut found = None;
        let ran = run_ticks(session.as_mut(), target as u32, progress, |s, done| {
            let i = done as usize;
            let hash = s.step(&replay.inputs[i]);
            found = walk::divergence(s, done, hash == hashes[i], &replay.events[i]);
            found.is_none()
        });
        if let Some(d) = found {
            let message = format!("replay diverged at tick {} ({})", d.index, d.what);
            return Err(error(ErrorCode::Replay, message));
        }
        let response = Response::Opened {
            session: String::new(),
            tick: session.tick(),
            hash: session.hash().to_hex(),
        };
        let response = self.adopt(session, response);
        ran.map_err(|mut e| {
            let id = self.sessions.last().map_or("", |(id, _)| id.as_str());
            e.message = format!("{}; the loaded session {id} is open there", e.message);
            e
        })?;
        Ok(response)
    }

    /// Re-runs a replay file from tick 0, at most `MAX_SEEK_TICK` ticks, and reports the first tick whose hash
    /// (checked first) or events differ. It reports progress and stops on a cancel as `step` does.
    fn verify(&self, path: &Path, progress: &dyn Progress) -> Result<Response, AgentError> {
        let replay = read_replay(&self.resolve(path)?)?;
        let entry = self.replay_entry(&replay)?;
        let found = walk::walk_replay(entry, &replay, progress, |_| Ok(true))?;
        Ok(Response::Verified {
            ok: found.is_none(),
            tick: found.map(|d| d.index),
            what: found.map(|d| d.what.to_string()),
        })
    }

    /// Opens on `config` (or the default), then applies each `--set` in turn, checking the config after each one
    /// as the command line does, so a bad value is reported against the override that caused it.
    fn open(
        &mut self,
        game: &str,
        seed: u32,
        config: Option<serde_json::Value>,
        sets: &[String],
    ) -> Result<Response, AgentError> {
        let entry = self.registry.get(game)?;
        let mut config = match config {
            Some(c) => c,
            None => default_config(entry)?,
        };
        let mut session = (entry.open)(config.clone(), seed)?;
        for set in sets {
            apply_overrides(&mut config, std::slice::from_ref(set))
                .map_err(|e| error(ErrorCode::BadConfig, e.to_string()))?;
            session = (entry.open)(config.clone(), seed).map_err(|e| AgentError {
                message: format!("--set {set}: {}", e.message),
                ..e
            })?;
        }
        let response = Response::Opened {
            session: String::new(),
            tick: session.tick(),
            hash: session.hash().to_hex(),
        };
        Ok(self.adopt(session, response))
    }

    /// Runs `ticks` ticks, gathering events up to `max_events` (counting any omitted). A cancel stops before the
    /// next tick, leaving the session at the whole tick reached with its recorded inputs matching its hashes.
    fn step(
        &mut self,
        id: &str,
        ticks: u32,
        inputs: &StepInputs,
        navigate: &[Option<game::UiDir>],
        max_events: Option<u32>,
        progress: &dyn Progress,
    ) -> Result<Response, AgentError> {
        if ticks > MAX_STEP_TICKS {
            let message = format!("step of {ticks} ticks is over the limit of {MAX_STEP_TICKS}");
            return Err(error(ErrorCode::Limit, message));
        }
        if let StepInputs::PerTick(list) = inputs
            && list.len() != ticks as usize
        {
            let message = format!(
                "{} per-tick inputs for a step of {ticks} ticks; there must be one per tick",
                list.len()
            );
            return Err(error(ErrorCode::BadInputs, message));
        }
        let s = self.session_mut(id)?;
        within_session_limit(s.tick(), ticks)?;
        let (mut events, mut ui_rejected, mut events_omitted) = (Vec::new(), Vec::new(), 0u64);
        run_ticks(s, ticks, progress, |s, done| {
            let mut input = *match inputs {
                StepInputs::Hold(held) => held,
                StepInputs::PerTick(list) => &list[done as usize],
            };
            let dir = navigate.get(done as usize).or(navigate.first()).copied();
            if let Some(dir) = dir.flatten() {
                input.ui = crate::widgets::navigate(s, dir);
            }
            let tick = s.tick();
            s.step(&input);
            let tick_events = s.last_events();
            match max_events {
                Some(cap) => {
                    let total = tick_events.len();
                    let room = (cap as usize).saturating_sub(events.len());
                    let take = room.min(total);
                    events.extend(tick_events.into_iter().take(take));
                    events_omitted = events_omitted.saturating_add((total - take) as u64);
                }
                None => events.extend(tick_events),
            }
            if let Some(r) = s.ui_rejection() {
                let reason = crate::widgets::reason(r);
                ui_rejected.push(UiRejected { tick, reason });
            }
            true
        })?;
        Ok(Response::Stepped {
            tick: s.tick(),
            hash: s.hash().to_hex(),
            events,
            ui_rejected,
            events_omitted,
        })
    }
}

/// Refuses a run of `ticks` from `tick` that would take a session past `MAX_SEEK_TICK`, the furthest tick `seek`,
/// `save` then `load`, and `verify` can reach again.
pub fn within_session_limit(tick: u32, ticks: u32) -> Result<(), AgentError> {
    if u64::from(tick) + u64::from(ticks) > u64::from(MAX_SEEK_TICK) {
        let message = format!(
            "step of {ticks} ticks from tick {tick} would pass the session limit of tick {MAX_SEEK_TICK}"
        );
        return Err(error(ErrorCode::Limit, message));
    }
    Ok(())
}

/// Runs `tick(session, done)` for `done` in `0..ticks`, reporting every `REPORT_EVERY` ticks and at the end. A cancel
/// is checked before each tick and stops at the whole tick reached; `tick` returning `false` ends the run early.
pub(crate) fn run_ticks(
    s: &mut dyn DynSession,
    ticks: u32,
    progress: &dyn Progress,
    mut tick: impl FnMut(&mut dyn DynSession, u32) -> bool,
) -> Result<(), AgentError> {
    for done in 0..ticks {
        if progress.cancelled() {
            let message = format!(
                "cancelled at tick {} after {done} of {ticks} ticks",
                s.tick()
            );
            return Err(error(ErrorCode::Cancelled, message));
        }
        let go_on = tick(s, done);
        if (done + 1).is_multiple_of(REPORT_EVERY) || !go_on {
            progress.report(done + 1, ticks);
        }
        if !go_on {
            return Ok(());
        }
    }
    if ticks == 0 || !ticks.is_multiple_of(REPORT_EVERY) {
        progress.report(ticks, ticks);
    }
    Ok(())
}

/// A capture failure with its whole cause chain.
fn capture_error(e: impl std::fmt::Display) -> AgentError {
    error(ErrorCode::Capture, format!("{e:#}"))
}

fn io_error(what: &str, path: &Path, e: &std::io::Error) -> AgentError {
    error(
        ErrorCode::Io,
        format!("cannot {what} {}: {e}", path.display()),
    )
}

/// Reads a replay file. A parse failure names the file, line and column but quotes nothing from it.
/// Refuses a replay this build cannot read: version 1 without a launch context, or version 2 with one (E4).
pub(crate) fn supported(replay: &GameReplay) -> Result<(), AgentError> {
    game::replay::supported_version(replay).map_err(|_| {
        let message = format!(
            "replay version {} is not supported (this build reads version {GAME_REPLAY_VERSION}, and version \
             {GAME_REPLAY_LAUNCH_VERSION} with a launch context)",
            replay.version
        );
        error(ErrorCode::Replay, message)
    })
}

/// A replay's session at tick 0: its game, config and seed, with its launch context when it has one.
pub(crate) fn open_replay(
    entry: &GameEntry,
    replay: &GameReplay,
) -> Result<Box<dyn DynSession>, AgentError> {
    if let Some(first) = replay.content.as_ref().and_then(|c| c.packs.first()) {
        return Err(crate::registry::session_error(SessionError::Content(
            Mismatch::Missing {
                id: first.id.clone(),
                version: first.version.clone(),
                hash: first.hash.clone(),
            },
        )));
    }
    let session = (entry.open)(replay.config.clone(), replay.seed)?;
    match &replay.launch {
        Some(launch) => session.relaunch(launch),
        None => Ok(session),
    }
}

fn read_replay(path: &Path) -> Result<GameReplay, AgentError> {
    let text = std::fs::read_to_string(path).map_err(|e| io_error("read", path, &e))?;
    serde_json::from_str(&text).map_err(|e| {
        let message = format!(
            "{} is not a valid game replay (line {}, column {})",
            path.display(),
            e.line(),
            e.column()
        );
        error(ErrorCode::Replay, message)
    })
}

fn default_config(entry: &GameEntry) -> Result<serde_json::Value, AgentError> {
    serde_json::from_str(entry.default_config).map_err(|e| {
        let message = format!(
            "the default config of {} is not valid JSON: {e}",
            entry.name
        );
        error(ErrorCode::BadConfig, message)
    })
}
