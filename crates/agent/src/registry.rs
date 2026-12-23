//! A type-erased game registry: every game behind one object-safe session trait.

use crate::engine::{Progress, REPORT_EVERY};
use crate::{AgentError, ErrorCode};
use fixed::StateHash;
use game::launch::LaunchContext;
use game::query::Condition;
use game::replay::{EventRecord, GameDivergence, GameReplay, verify};
use game::repro::{BugBundle, Check, ReproError, check};
use game::session::{Session, SessionError};
use game::widget::Rejection;
use game::{Color, DrawList, Game, Inputs, RenderPlan, ShaderSource, UiTree, View};

/// Snapshot interval for sessions opened through the registry.
pub const SNAPSHOT_EVERY: u32 = 60;

/// A running game of any type.
pub trait DynSession: Send {
    fn game(&self) -> &'static str;
    fn tick(&self) -> u32;
    fn hash(&self) -> StateHash;
    fn step(&mut self, inputs: &Inputs) -> StateHash;
    /// Steps offering the game's probes to `log` (replay-queries rule 9); otherwise as `step`.
    fn step_probed(&mut self, inputs: &Inputs, log: &mut game::probe::ProbeLog) -> StateHash;
    fn last_events(&self) -> Vec<EventRecord>;
    fn seek(&mut self, tick: u32) -> Result<StateHash, AgentError>;
    /// Like `seek`, reporting the ticks it re-runs and stopping, with the session unchanged, on a cancel.
    fn seek_with(&mut self, tick: u32, progress: &dyn Progress) -> Result<StateHash, AgentError>;
    fn state_json(&self) -> Result<serde_json::Value, AgentError>;
    fn record(&self) -> GameReplay;
    fn fork(&self) -> Box<dyn DynSession>;
    /// Stops recording (`Session::stop_recording`): later steps keep only the last tick's events, and the session can
    /// no longer seek or record. The replay walker calls it so a long walk costs no memory for its length.
    fn stop_recording(&mut self);
    fn draw(&self, out: &mut DrawList);
    /// Writes the session's 3D draw list (`Game::draw_3d`); empty for pure-2D games.
    fn draw_3d(&self, _out: &mut game::d3::DrawList3d) {}
    /// Writes the session's 3D spatial descriptors (`Game::spatial_3d`); empty by default.
    fn spatial_3d(&self, _out: &mut game::d3::SpatialWorld3d) {}
    fn view(&self) -> View;
    /// The colour behind everything drawn; `None` keeps the renderer's default.
    fn background(&self) -> Option<Color> {
        None
    }
    /// The game's ambient light level (`Game::ambient`); the default is full daylight.
    fn ambient(&self) -> u8 {
        255
    }
    /// The game's ticks per second (`Game::TICK_RATE`).
    fn tick_rate(&self) -> u32 {
        60
    }
    /// Writes the game's render plan for the current state (`Game::render`); the default asks for nothing.
    fn render(&self, _plan: &mut RenderPlan) {}
    /// The game's shaders (`Game::shaders`).
    fn shaders(&self) -> &'static [ShaderSource] {
        &[]
    }
    /// The game's virtual screen (`Game::SCREEN`); the default is the landscape screen.
    fn screen(&self) -> game::Screen {
        game::Screen::LANDSCAPE
    }
    /// The game's widget tree for the current state (`Game::ui`); the default declares nothing.
    fn ui_tree(&self) -> UiTree {
        UiTree::default()
    }
    /// Why the last step's UI action was dropped, if it was.
    fn ui_rejection(&self) -> Option<Rejection> {
        None
    }
    /// The same game, config and seed at tick 0 with a replay's launch context (E4), so a recorded launched
    /// session replays as it ran. The default refuses: a session type must say how it carries a context.
    fn relaunch(&self, _launch: &LaunchContext) -> Result<Box<dyn DynSession>, AgentError> {
        Err(AgentError {
            code: ErrorCode::Replay,
            message: format!("{} sessions cannot carry a launch context", self.game()),
            valid: Vec::new(),
        })
    }
}

/// Maps a session failure to an agent error, keeping its message.
pub fn session_error(e: SessionError) -> AgentError {
    let code = match e {
        SessionError::Config(_) => ErrorCode::BadConfig,
        SessionError::WrongGame { .. }
        | SessionError::Version(_)
        | SessionError::Parse(_)
        | SessionError::NoSnapshot { .. }
        | SessionError::PastEnd { .. }
        | SessionError::Resumed { .. }
        | SessionError::Unrecorded
        | SessionError::Content(_) => ErrorCode::Replay,
    };
    AgentError {
        code,
        message: e.to_string(),
        valid: Vec::new(),
    }
}

impl<G: Game + 'static> DynSession for Session<G>
where
    G::State: Send + 'static,
{
    fn game(&self) -> &'static str {
        G::NAME
    }
    fn relaunch(&self, launch: &LaunchContext) -> Result<Box<dyn DynSession>, AgentError> {
        let session = self
            .relaunched(Some(launch.clone()))
            .map_err(session_error)?;
        Ok(Box::new(session))
    }
    fn tick(&self) -> u32 {
        self.tick_index()
    }
    fn hash(&self) -> StateHash {
        Session::hash(self)
    }
    fn step(&mut self, inputs: &Inputs) -> StateHash {
        Session::step(self, inputs)
    }
    fn step_probed(&mut self, inputs: &Inputs, log: &mut game::probe::ProbeLog) -> StateHash {
        Session::step_probed(self, inputs, log)
    }
    fn last_events(&self) -> Vec<EventRecord> {
        self.events().iter().map(EventRecord::from).collect()
    }
    fn seek(&mut self, tick: u32) -> Result<StateHash, AgentError> {
        Session::seek(self, tick).map_err(session_error)
    }
    fn seek_with(&mut self, tick: u32, progress: &dyn Progress) -> Result<StateHash, AgentError> {
        let from = self.tick_index();
        let mut ran = 0;
        let hash = Session::seek_with(self, tick, |done, total| {
            if done > 0 && done.is_multiple_of(REPORT_EVERY) {
                progress.report(done, total);
            }
            ran = total;
            !progress.cancelled()
        })
        .map_err(session_error)?;
        match hash {
            Some(hash) => {
                progress.report(ran, ran);
                Ok(hash)
            }
            None => Err(AgentError {
                code: ErrorCode::Cancelled,
                message: format!(
                    "seek to tick {tick} cancelled; the session is still at tick {from}"
                ),
                valid: Vec::new(),
            }),
        }
    }
    fn state_json(&self) -> Result<serde_json::Value, AgentError> {
        Session::state_json(self).map_err(session_error)
    }
    fn record(&self) -> GameReplay {
        Session::record(self)
    }
    fn fork(&self) -> Box<dyn DynSession> {
        Box::new(self.clone())
    }
    fn stop_recording(&mut self) {
        Session::stop_recording(self);
    }
    fn draw(&self, out: &mut DrawList) {
        G::draw(self.state(), out);
    }
    fn draw_3d(&self, out: &mut game::d3::DrawList3d) {
        G::draw_3d(self.state(), out);
    }
    fn spatial_3d(&self, out: &mut game::d3::SpatialWorld3d) {
        G::spatial_3d(self.state(), out);
    }
    fn view(&self) -> View {
        G::view(self.state())
    }
    fn background(&self) -> Option<Color> {
        G::background(self.state())
    }
    fn ambient(&self) -> u8 {
        G::ambient(self.state())
    }
    fn tick_rate(&self) -> u32 {
        G::TICK_RATE
    }
    fn render(&self, plan: &mut RenderPlan) {
        G::render(self.state(), plan);
    }
    fn shaders(&self) -> &'static [ShaderSource] {
        G::shaders()
    }
    fn ui_tree(&self) -> UiTree {
        UiTree::of::<G>(self.state())
    }
    fn screen(&self) -> game::Screen {
        G::SCREEN
    }
    fn ui_rejection(&self) -> Option<Rejection> {
        Session::ui_rejection(self)
    }
}

/// One registered game: plain data and function pointers, so entries are cloneable and generic-free.
#[derive(Clone)]
pub struct GameEntry {
    pub name: &'static str,
    pub tick_rate: u32,
    pub description: &'static str,
    pub default_config: &'static str,
    pub schema: fn() -> serde_json::Value,
    pub open: fn(serde_json::Value, u32) -> Result<Box<dyn DynSession>, AgentError>,
    pub verify: fn(&GameReplay) -> Result<Option<GameDivergence>, AgentError>,
    /// The game type's path (`std::any::type_name`), as a test in its package names it.
    pub type_path: &'static str,
    /// Checks a bug report on this build of the game ([`game::repro::check`]).
    pub repro: fn(&BugBundle, Option<&Condition>) -> Result<Check, ReproError>,
    /// The game's goal bots (design by goals, rule 25); empty from [`entry`], filled by the app's catalog.
    pub bots: Vec<goals::runner::GoalRunner>,
}

fn schema_of<G: Game>() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(G::Config)).unwrap_or(serde_json::Value::Null)
}

fn open_of<G: Game + 'static>(
    config: serde_json::Value,
    seed: u32,
) -> Result<Box<dyn DynSession>, AgentError>
where
    G::State: Send + 'static,
{
    let session = Session::<G>::from_json(config, seed, SNAPSHOT_EVERY).map_err(session_error)?;
    Ok(Box::new(session))
}

fn verify_of<G: Game>(r: &GameReplay) -> Result<Option<GameDivergence>, AgentError> {
    verify::<G>(r).map_err(session_error)
}

/// The registry entry for game `G`.
pub fn entry<G: Game + 'static>(
    default_config: &'static str,
    description: &'static str,
) -> GameEntry
where
    G::State: Send + 'static,
{
    GameEntry {
        name: G::NAME,
        tick_rate: G::TICK_RATE,
        description,
        default_config,
        schema: schema_of::<G>,
        open: open_of::<G>,
        verify: verify_of::<G>,
        type_path: std::any::type_name::<G>(),
        repro: check::<G>,
        bots: Vec::new(),
    }
}

/// Every game the agent can open.
#[derive(Clone, Default)]
pub struct Registry {
    pub entries: Vec<GameEntry>,
}

impl Registry {
    pub fn get(&self, name: &str) -> Result<&GameEntry, AgentError> {
        self.entries
            .iter()
            .find(|e| e.name == name)
            .ok_or_else(|| AgentError {
                code: ErrorCode::UnknownGame,
                message: format!("unknown game {name:?}"),
                valid: self.entries.iter().map(|e| e.name.to_string()).collect(),
            })
    }
}
