//! A running game with its recorded inputs, periodic snapshots and seek.

use crate::ctx::TickEvents;
use crate::launch::LaunchContext;
use crate::prelude::*;
use crate::probe::ProbeLog;
use crate::profile::ScopeRecorder;
use crate::replay::{
    EventRecord, GAME_REPLAY_CONTENT_VERSION, GAME_REPLAY_LAUNCH_VERSION, GAME_REPLAY_VERSION,
    GameReplay, supported_version,
};
use crate::snapshots::Snapshots;
use crate::widget::Rejection;
use crate::{
    ConfigError, Event, EventPositions, EventPositions3d, Game, Inputs, StateHasher, TickCtx,
    UiAction, UiTree,
};
use content::{ContentLibrary, ContentSet, Limits, Mismatch};
use fixed::StateHash;

/// Why a session or replay operation failed.
#[derive(thiserror::Error, Debug)]
pub enum SessionError {
    #[error("replay is for game {found:?}, expected {expected:?}")]
    WrongGame { expected: String, found: String },
    #[error("unsupported replay version {0}")]
    Version(u32),
    #[error("config: {0}")]
    Config(String),
    #[error("parse: {0}")]
    Parse(String),
    #[error("no snapshot at or before tick {tick}")]
    NoSnapshot { tick: u32 },
    #[error("tick {tick} is past the last recorded tick {last}")]
    PastEnd { tick: u32, last: u32 },
    #[error("the session resumed at tick {start}, so it holds no replay from tick 0")]
    Resumed { start: u32 },
    #[error("the session is unrecorded, so it holds no replay and cannot seek")]
    Unrecorded,
    /// The replay names content packs that are missing, changed or ordered differently (rules 13 and 17).
    #[error("the replay needs content that is not loaded: {0}")]
    Content(Mismatch),
}

/// One game, its seed, and everything needed to move to any recorded tick and to record a replay.
/// `hashes[i]` and `events_log[i]` belong to the state after tick `start + i + 1`; `start` is 0 unless the session
/// was resumed from a saved state.
pub struct Session<G: Game> {
    config: serde_json::Value,
    seed: u32,
    launch: Option<LaunchContext>,
    /// The content packs the session runs with (contract rule 14): part of its identity, never changed.
    content: ContentSet,
    start: u32,
    every: u32,
    state: G::State,
    tick: u32,
    inputs: Vec<Inputs>,
    hashes: Vec<StateHash>,
    events_log: Vec<TickEvents>,
    snapshots: Snapshots<G>,
    /// Whether the state was given rather than played to from tick 0, so there is no replay, even with `start` 0.
    resumed: bool,
    edited_at: Option<u32>,
    rejection: Option<Rejection>,
    /// False for [`Session::unrecorded`]: no input, hash or event logs and no snapshots.
    recorded: bool,
    /// The last tick's events and positions, kept only when unrecorded (the logs hold them otherwise).
    last: TickEvents,
    /// The last step's mod log lines (contract rule 24); `seek` clears them.
    mod_logs: Vec<(usize, String)>,
}

impl<G: Game> Session<G> {
    /// Starts at tick 0, keeping a snapshot every `snapshot_every` ticks (at least 1).
    pub fn new(
        config: G::Config,
        seed: u32,
        snapshot_every: u32,
    ) -> Result<Session<G>, ConfigError> {
        let json = serde_json::to_value(&config).map_err(|e| ConfigError::Invalid {
            field: "config".into(),
            problem: e.to_string(),
        })?;
        Session::build(
            json,
            &config,
            seed,
            None,
            ContentSet::empty(),
            snapshot_every,
        )
    }

    /// Like [`Session::launched`] (or [`Session::new`] without a launch context), running with `content`, which the
    /// session keeps and checks the config with through [`Game::init_content`].
    pub fn with_content(
        config: G::Config,
        seed: u32,
        launch: Option<LaunchContext>,
        content: ContentSet,
        snapshot_every: u32,
    ) -> Result<Session<G>, SessionError> {
        let json =
            serde_json::to_value(&config).map_err(|e| SessionError::Config(e.to_string()))?;
        Session::build(json, &config, seed, launch, content, snapshot_every)
            .map_err(|e| SessionError::Config(e.to_string()))
    }

    /// A session that keeps only the current state, tick, hash and the last tick's events (design-by-goals rule 8a):
    /// it appends nothing to its input, hash or event logs and keeps no snapshots, so a long run costs no memory for
    /// its length. Its states, hashes and events equal a recorded session's for the same inputs. It cannot record a
    /// replay or seek ([`SessionError::Unrecorded`]).
    pub fn unrecorded(config: G::Config, seed: u32) -> Result<Session<G>, SessionError> {
        Session::unrecorded_in(config, seed, ContentSet::empty())
    }

    /// [`Session::unrecorded`] running with `content`.
    pub fn unrecorded_in(
        config: G::Config,
        seed: u32,
        content: ContentSet,
    ) -> Result<Session<G>, SessionError> {
        let mut session = Session::with_content(config, seed, None, content, u32::MAX)?;
        session.snapshots = Snapshots::none();
        session.recorded = false;
        Ok(session)
    }

    /// Turns this session into an unrecorded one from now on (as [`Session::unrecorded`]): its logs and snapshots are
    /// dropped and later steps keep only the last tick's events, so a long walk over a replay costs no memory for its
    /// length. It can no longer record a replay or seek. Used by the agent's replay walker.
    pub fn stop_recording(&mut self) {
        let last = self.current_events().cloned().unwrap_or_default();
        (self.inputs, self.hashes, self.events_log) = (Vec::new(), Vec::new(), Vec::new());
        self.snapshots = Snapshots::none();
        self.recorded = false;
        self.last = last;
    }

    /// Like `new`, with the host's launch context, which the session keeps and records.
    pub fn launched(
        config: G::Config,
        seed: u32,
        launch: LaunchContext,
        snapshot_every: u32,
    ) -> Result<Session<G>, ConfigError> {
        let json = serde_json::to_value(&config).map_err(|e| ConfigError::Invalid {
            field: "config".into(),
            problem: e.to_string(),
        })?;
        Session::build(
            json,
            &config,
            seed,
            Some(launch),
            ContentSet::empty(),
            snapshot_every,
        )
    }

    /// Like `new`, from config JSON (what a replay or a config file holds). A config that does not
    /// match the game's schema or fails validation is `SessionError::Config`.
    pub fn from_json(
        config: serde_json::Value,
        seed: u32,
        snapshot_every: u32,
    ) -> Result<Session<G>, SessionError> {
        Session::from_json_launched(config, seed, None, snapshot_every)
    }

    /// Like `from_json`, starting from `init_launched` when there is a launch context.
    pub fn from_json_launched(
        config: serde_json::Value,
        seed: u32,
        launch: Option<LaunchContext>,
        snapshot_every: u32,
    ) -> Result<Session<G>, SessionError> {
        Session::from_json_in(config, seed, launch, ContentSet::empty(), snapshot_every)
    }

    /// Like `from_json_launched`, running with `content`.
    pub fn from_json_in(
        config: serde_json::Value,
        seed: u32,
        launch: Option<LaunchContext>,
        content: ContentSet,
        snapshot_every: u32,
    ) -> Result<Session<G>, SessionError> {
        let parsed: G::Config = serde_json::from_value(config.clone())
            .map_err(|e| SessionError::Config(e.to_string()))?;
        Session::build(config, &parsed, seed, launch, content, snapshot_every)
            .map_err(|e| SessionError::Config(e.to_string()))
    }

    /// A new session at tick 0 from a replay's config, seed and launch context, after checking its game and version.
    pub fn from_replay(
        replay: &GameReplay,
        snapshot_every: u32,
    ) -> Result<Session<G>, SessionError> {
        if replay.game != G::NAME {
            return Err(SessionError::WrongGame {
                expected: G::NAME.to_string(),
                found: replay.game.clone(),
            });
        }
        supported_version(replay)?;
        if let Some(first) = replay.content.as_ref().and_then(|c| c.packs.first()) {
            return Err(SessionError::Content(Mismatch::Missing {
                id: first.id.clone(),
                version: first.version.clone(),
                hash: first.hash.clone(),
            }));
        }
        let (config, launch) = (replay.config.clone(), replay.launch.clone());
        Session::from_json_launched(config, replay.seed, launch, snapshot_every)
    }

    /// [`Session::from_replay`] resolving the replay's content in `library`: exactly the recorded packs, by hash and
    /// in order, or `SessionError::Content` naming the first difference (rule 13). A replay without content needs
    /// nothing from the library.
    pub fn from_replay_in(
        replay: &GameReplay,
        library: &ContentLibrary,
        snapshot_every: u32,
    ) -> Result<Session<G>, SessionError> {
        if replay.game != G::NAME {
            return Err(SessionError::WrongGame {
                expected: G::NAME.to_string(),
                found: replay.game.clone(),
            });
        }
        supported_version(replay)?;
        let content = match &replay.content {
            Some(manifest) => library
                .resolve(G::NAME, manifest, &Limits::DEFAULT)
                .map_err(SessionError::Content)?,
            None => ContentSet::empty(),
        };
        let (config, launch) = (replay.config.clone(), replay.launch.clone());
        Session::from_json_in(config, replay.seed, launch, content, snapshot_every)
    }

    /// A new session at tick 0 with this session's config, seed and snapshot interval and the given context.
    /// The content set is kept.
    pub fn relaunched(&self, launch: Option<LaunchContext>) -> Result<Session<G>, SessionError> {
        Session::from_json_in(
            self.config.clone(),
            self.seed,
            launch,
            self.content.clone(),
            self.every,
        )
    }

    /// The launch context the session started with, if any.
    pub fn launch(&self) -> Option<&LaunchContext> {
        self.launch.as_ref()
    }

    /// The content packs the session runs with: the empty set unless it was given some.
    pub fn content(&self) -> &ContentSet {
        &self.content
    }

    /// The mod log lines of the last step (contract rule 24): presentation only, empty after a seek.
    pub fn mod_logs(&self) -> &[(usize, String)] {
        &self.mod_logs
    }

    /// Continues a game from a saved `state` at `tick`, as if it had been played there from `config` and `seed`:
    /// stepping on gives the same hashes and events as the original run. The config is checked like `from_json`.
    /// The session holds ticks from `tick` on only, so seeking before it is `NoSnapshot` and it records no replay
    /// (see [`Session::try_record`]).
    pub fn resume(
        config: serde_json::Value,
        seed: u32,
        tick: u32,
        state: G::State,
        snapshot_every: u32,
    ) -> Result<Session<G>, SessionError> {
        Session::resume_launched(config, seed, tick, state, None, snapshot_every)
    }

    /// [`Session::resume`] keeping the launch context the saved session started with, without its profile (the
    /// state holds the game's own copy). The config is checked as `resume` checks it; `init_launched` never runs
    /// with this context, since the state is the saved one.
    pub fn resume_launched(
        config: serde_json::Value,
        seed: u32,
        tick: u32,
        state: G::State,
        launch: Option<LaunchContext>,
        snapshot_every: u32,
    ) -> Result<Session<G>, SessionError> {
        Session::resume_in(
            config,
            seed,
            tick,
            state,
            launch,
            ContentSet::empty(),
            snapshot_every,
        )
    }

    /// [`Session::resume_launched`] running with `content`: the config is checked with `init_content` and this set,
    /// never with the empty set.
    pub fn resume_in(
        config: serde_json::Value,
        seed: u32,
        tick: u32,
        state: G::State,
        launch: Option<LaunchContext>,
        content: ContentSet,
        snapshot_every: u32,
    ) -> Result<Session<G>, SessionError> {
        let launch = launch
            .map(|l| {
                settled(LaunchContext {
                    profile: None,
                    saves: Vec::new(),
                    ..l
                })
            })
            .transpose()
            .map_err(|e| SessionError::Config(e.to_string()))?;
        let mut session = Session::from_json_in(config, seed, None, content, snapshot_every)?;
        session.launch = launch;
        Ok(session.resumed_at(tick, state))
    }

    /// This session put at `tick` with `state`, as [`Session::resume_in`] opens one: it keeps its config, seed, packs
    /// and launch context (without the profile and saves, since the state holds the game's own copy) and drops what it
    /// recorded. A caller that opened it with the running session's launch context has so checked the config against
    /// that context, which `resume_in` does not, with one `init`.
    pub fn resumed_at(mut self, tick: u32, state: G::State) -> Session<G> {
        if let Some(launch) = self.launch.as_mut() {
            (launch.profile, launch.saves) = (None, Vec::new());
        }
        (self.inputs, self.hashes, self.events_log) = (Vec::new(), Vec::new(), Vec::new());
        (self.last, self.mod_logs) = (TickEvents::default(), Vec::new());
        (self.edited_at, self.rejection) = (None, None);
        (self.start, self.tick, self.resumed) = (tick, tick, true);
        self.snapshots = Snapshots::starting(tick, state.clone());
        self.state = state;
        self
    }

    /// Whether the session went on from a given state (a loaded save, a live config edit) instead of tick 0's.
    pub fn is_resumed(&self) -> bool {
        self.resumed
    }

    /// The seed every tick's random numbers come from.
    pub fn seed(&self) -> u32 {
        self.seed
    }

    /// The config the session started from, as JSON.
    pub fn config_json(&self) -> &serde_json::Value {
        &self.config
    }

    /// The first tick the session holds: 0, or the tick it was resumed at.
    pub fn start_tick(&self) -> u32 {
        self.start
    }

    fn build(
        json: serde_json::Value,
        config: &G::Config,
        seed: u32,
        mut launch: Option<LaunchContext>,
        content: ContentSet,
        every: u32,
    ) -> Result<Session<G>, ConfigError> {
        // A `null` profile is no profile (a replay would read it back as `None`).
        if let Some(l) = launch
            .as_mut()
            .filter(|l| l.profile.as_ref().is_some_and(|p| p.is_null()))
        {
            l.profile = None;
        }
        // The context the game starts from is exactly what a replay of this session reads back: serde_json does not
        // round-trip every decimal number exactly, so settle it as JSON text first.
        let launch = launch.map(settled).transpose()?;
        let state = G::init_content(config, seed, launch.as_ref(), &content)?;
        Ok(Session {
            config: json,
            seed,
            launch,
            content,
            start: 0,
            every: every.max(1),
            snapshots: Snapshots::starting(0, state.clone()),
            state,
            tick: 0,
            inputs: Vec::new(),
            hashes: Vec::new(),
            events_log: Vec::new(),
            resumed: false,
            edited_at: None,
            rejection: None,
            recorded: true,
            last: TickEvents::default(),
            mod_logs: Vec::new(),
        })
    }

    /// A context for tick `tick` carrying the session's content.
    fn ctx(&self, tick: u32) -> TickCtx {
        TickCtx::new(self.seed, tick).with_content(self.content.clone())
    }

    /// Runs one tick and records its inputs, hash and events. Each axis is clamped to `-1..=1` first, and a UI
    /// action is checked against the tree of the current state (Fixed rule 3 of the UI contract): it is made
    /// canonical, or dropped with the reason kept for [`Session::ui_rejection`]. The clamped and checked inputs are
    /// what is recorded. After a `seek` this replaces the recorded future from the current tick on.
    pub fn step(&mut self, inputs: &Inputs) -> StateHash {
        self.step_with(inputs, None, None)
    }

    /// Like [`Session::step`], offering the game's probes to `log`'s filters (replay-queries rule 9). The state,
    /// events, hash and replay are the same as `step` gives, as long as the probes only read.
    pub fn step_probed(&mut self, inputs: &Inputs, log: &mut ProbeLog) -> StateHash {
        self.step_with(inputs, None, Some(log))
    }

    /// Like [`Session::step`], attaching `recorder` to `TickCtx` out of band so the game's profile
    /// scopes record into it without touching the state, events, hash or replay.
    pub fn step_profiled(&mut self, inputs: &Inputs, recorder: &mut ScopeRecorder) -> StateHash {
        self.step_with(inputs, Some(recorder), None)
    }

    /// Runs one tick like [`Session::step`] without calculating the hash of the new state, for a machine on which that
    /// costs more than the tick itself. [`Session::hash`] still gives it. A recorded session needs the hash of every
    /// tick, so there this is the same as `step`.
    pub fn advance(&mut self, inputs: &Inputs) {
        if self.recorded {
            self.step(inputs);
        } else if inputs.is_settled() {
            self.rejection = None;
            self.last = self.tick_with(inputs, None, None);
        } else {
            let prepared = self.prepare(inputs);
            self.last = self.tick_with(&prepared, None, None);
        }
    }

    fn step_with(
        &mut self,
        inputs: &Inputs,
        recorder: Option<&mut ScopeRecorder>,
        probes: Option<&mut ProbeLog>,
    ) -> StateHash {
        let inputs = self.prepare(inputs);
        let output = self.tick_with(&inputs, recorder, probes);
        let hash = self.hash();
        if !self.recorded {
            self.last = output;
            return hash;
        }
        self.inputs.push(inputs);
        self.hashes.push(hash);
        self.events_log.push(output);
        if self.tick.is_multiple_of(self.every) {
            self.keep_snapshot(false);
        }
        hash
    }

    /// The inputs that the next tick gets for `inputs`, and the reason kept if their UI action was dropped.
    fn prepare(&mut self, inputs: &Inputs) -> Inputs {
        let clamped = inputs.clamped();
        let candidate = clamped.ui.map(|action| (clamped.ui_player(), action));
        let (prepared, rejection) =
            prepare_inputs::<G>(&self.state, &clamped, candidate.as_slice());
        self.rejection = rejection;
        prepared
    }

    /// Runs one tick with inputs that are prepared, and returns what the game gave besides its state.
    fn tick_with(
        &mut self,
        inputs: &Inputs,
        recorder: Option<&mut ScopeRecorder>,
        probes: Option<&mut ProbeLog>,
    ) -> TickEvents {
        if ((self.tick - self.start) as usize) < self.inputs.len() {
            self.truncate_future();
        }
        let mut ctx = self.ctx(self.tick);
        let state = &mut self.state;
        let run = |ctx: &mut TickCtx| match recorder {
            Some(rec) => ctx.with_profiler(rec, |ctx| G::tick(state, inputs, ctx)),
            None => G::tick(state, inputs, ctx),
        };
        match probes {
            Some(log) => ctx.with_probes(log, run),
            None => run(&mut ctx),
        }
        self.tick += 1;
        let (output, mod_logs) = ctx.into_parts();
        self.mod_logs = mod_logs;
        output
    }

    fn truncate_future(&mut self) {
        let keep = (self.tick - self.start) as usize;
        self.inputs.truncate(keep);
        self.hashes.truncate(keep);
        self.events_log.truncate(keep);
        self.snapshots.truncate(self.tick.saturating_add(1));
        // Replacing the ticks before an edit replaces the edit too.
        if self.edited_at.is_some_and(|t| t > self.tick) {
            self.edited_at = None;
        }
    }

    fn keep_snapshot(&mut self, edited: bool) {
        let state = self.state.clone();
        for _ in 0..self.snapshots.push(self.tick, state, edited) {
            self.every = self.every.saturating_mul(2);
        }
    }

    /// Changes the current state, for tests that set up a situation directly. A game's state should only change by
    /// ticking, so an edit breaks the link between the recorded inputs and the state. In a recorded session,
    /// the future past the current tick is dropped and the edited state becomes a checkpoint that survives
    /// snapshot thinning. `edited_at` remembers the first edited tick until a branch replaces it. A replay
    /// recorded from an edited session verifies only up to that tick, because replays start from the config.
    pub fn with_state<R>(&mut self, edit: impl FnOnce(&mut G::State) -> R) -> R {
        self.truncate_future();
        let out = edit(&mut self.state);
        if !self.recorded {
            self.edited_at.get_or_insert(self.tick);
            return out;
        }
        self.snapshots.truncate(self.tick);
        self.keep_snapshot(true);
        self.edited_at.get_or_insert(self.tick);
        out
    }

    /// The first tick whose state was changed by `with_state`, or `None` when the state only ever came from ticking.
    pub fn edited_at(&self) -> Option<u32> {
        self.edited_at
    }

    /// Why the last step's UI action was dropped, if it was.
    pub fn ui_rejection(&self) -> Option<Rejection> {
        self.rejection
    }

    pub fn tick_index(&self) -> u32 {
        self.tick
    }

    pub fn state(&self) -> &G::State {
        &self.state
    }

    pub(crate) fn into_state(self) -> G::State {
        self.state
    }

    pub fn hash(&self) -> StateHash {
        let mut h = StateHasher::new();
        G::hash(&self.state, &mut h);
        h.finish()
    }

    /// The events of the last tick run (or, after a seek, of the tick seeked to).
    pub fn events(&self) -> &[Event] {
        self.current_events().map_or(&[], |tick| &tick.events)
    }

    /// Positions attached to the events returned by `events()`.
    pub fn event_positions(&self) -> &EventPositions {
        static EMPTY: EventPositions = EventPositions::new();
        self.current_events().map_or(&EMPTY, |tick| &tick.positions)
    }

    /// 3D positions attached to the events returned by `events()`.
    pub fn event_positions_3d(&self) -> &EventPositions3d {
        static EMPTY: EventPositions3d = EventPositions3d::new();
        self.current_events()
            .map_or(&EMPTY, |tick| &tick.positions_3d)
    }

    fn current_events(&self) -> Option<&TickEvents> {
        if !self.recorded {
            return Some(&self.last);
        }
        (self.tick - self.start)
            .checked_sub(1)
            .and_then(|index| self.events_log.get(index as usize))
    }

    /// The state as JSON. Fails if the game's state cannot be represented (for example a non-string map key).
    pub fn state_json(&self) -> Result<serde_json::Value, SessionError> {
        serde_json::to_value(&self.state).map_err(|e| SessionError::Parse(e.to_string()))
    }

    /// The recorded inputs, from [`Session::start_tick`] on (the future too, after a seek back).
    pub fn recorded_inputs(&self) -> &[Inputs] {
        &self.inputs
    }

    /// How many snapshots are held, including up to 64 automatic snapshots and the explicit
    /// checkpoints made with [`Session::with_state`].
    pub fn snapshot_count(&self) -> usize {
        self.snapshots.len()
    }

    /// What the snapshots hold together besides the first, by [`Game::snapshot_bytes`]. Past the byte budget the
    /// session thins automatic snapshots, while explicit edit checkpoints remain part of the history.
    pub fn snapshot_bytes(&self) -> u64 {
        self.snapshots.bytes()
    }

    /// Puts the session at `tick` (the state after that many ticks) by restoring the latest snapshot
    /// at or before it and re-running the recorded inputs. Seeking past the last recorded tick is an
    /// error and changes nothing.
    pub fn seek(&mut self, tick: u32) -> Result<StateHash, SessionError> {
        match self.seek_with(tick, |_, _| true)? {
            Some(hash) => Ok(hash),
            None => Ok(self.hash()),
        }
    }

    /// Like `seek`, calling `keep_going(done, total)` before each of the `total` ticks it re-runs; once that returns
    /// `false` it stops, changes nothing and returns `None`.
    pub fn seek_with(
        &mut self,
        tick: u32,
        mut keep_going: impl FnMut(u32, u32) -> bool,
    ) -> Result<Option<StateHash>, SessionError> {
        if !self.recorded {
            return Err(SessionError::Unrecorded);
        }
        let last = self.start + self.inputs.len() as u32;
        if tick > last {
            return Err(SessionError::PastEnd { tick, last });
        }
        let (from, snap) = self
            .snapshots
            .before(tick)
            .ok_or(SessionError::NoSnapshot { tick })?;
        let mut state = snap.clone();
        for t in from..tick {
            if !keep_going(t - from, tick - from) {
                return Ok(None);
            }
            let mut ctx = self.ctx(t);
            G::tick(
                &mut state,
                &self.inputs[(t - self.start) as usize],
                &mut ctx,
            );
        }
        self.state = state;
        self.tick = tick;
        self.mod_logs.clear();
        Ok(Some(self.hash()))
    }

    /// The replay of this session, or `Resumed` for a session resumed from a saved state, whose replay could not
    /// start from tick 0.
    pub fn try_record(&self) -> Result<GameReplay, SessionError> {
        if !self.recorded {
            return Err(SessionError::Unrecorded);
        }
        match self.resumed {
            false => Ok(self.record()),
            true => Err(SessionError::Resumed { start: self.start }),
        }
    }

    /// The replay of this session. For a resumed session it holds only the ticks from [`Session::start_tick`] on and
    /// will not verify from the config; use [`Session::try_record`] where that matters. Panics on an unrecorded
    /// session, which holds no inputs to record.
    pub fn record(&self) -> GameReplay {
        assert!(
            self.recorded,
            "Session::record on an unrecorded session (Session::unrecorded keeps no inputs)"
        );
        let content = (!self.content.is_empty()).then(|| self.content.manifest());
        GameReplay {
            version: match (&content, &self.launch) {
                (Some(_), _) => GAME_REPLAY_CONTENT_VERSION,
                (None, Some(_)) => GAME_REPLAY_LAUNCH_VERSION,
                (None, None) => GAME_REPLAY_VERSION,
            },
            game: G::NAME.to_string(),
            config: self.config.clone(),
            seed: self.seed,
            inputs: self.inputs.clone(),
            hashes: self.hashes.iter().map(|h| h.to_hex()).collect(),
            events: self
                .events_log
                .iter()
                .map(|tick| tick.events.iter().map(EventRecord::from).collect())
                .collect(),
            event_positions: self
                .events_log
                .iter()
                .enumerate()
                .filter(|(_, tick)| !tick.positions.is_empty())
                .map(|(index, tick)| (index as u32, tick.positions.clone()))
                .collect(),
            event_positions_3d: self
                .events_log
                .iter()
                .enumerate()
                .filter(|(_, tick)| !tick.positions_3d.is_empty())
                .map(|(index, tick)| (index as u32, tick.positions_3d.clone()))
                .collect(),
            launch: self.launch.clone(),
            content,
        }
    }
}

impl<G: Game> Clone for Session<G> {
    fn clone(&self) -> Self {
        Session {
            config: self.config.clone(),
            seed: self.seed,
            launch: self.launch.clone(),
            content: self.content.clone(),
            start: self.start,
            every: self.every,
            state: self.state.clone(),
            tick: self.tick,
            inputs: self.inputs.clone(),
            hashes: self.hashes.clone(),
            events_log: self.events_log.clone(),
            snapshots: self.snapshots.clone(),
            resumed: self.resumed,
            edited_at: self.edited_at,
            rejection: self.rejection,
            recorded: self.recorded,
            last: self.last.clone(),
            mod_logs: self.mod_logs.clone(),
        }
    }
}

/// Clamps `inputs` (whose own `ui` is ignored), then checks `candidates` (slot, action) in the order given against
/// `UiTree::of::<G>(state)` (UI contract rule 3) and keeps the first that passes as `ui`, with its slot as
/// `net.ui_player` when `net` is present (rule 9). With none passing, `ui` is `None` and `ui_player` is 0.
/// Returns the inputs to run and record, and the rejection of the first candidate if it was rejected.
pub fn prepare_inputs<G: Game>(
    state: &G::State,
    inputs: &Inputs,
    candidates: &[(usize, UiAction)],
) -> (Inputs, Option<Rejection>) {
    let mut prepared = Inputs {
        ui: None,
        ..*inputs
    }
    .clamped();
    if candidates.is_empty() {
        return (prepared, None);
    }
    let tree = UiTree::of::<G>(state);
    let mut first_rejection = None;
    for (index, &(slot, action)) in candidates.iter().enumerate() {
        match tree.check(action) {
            Ok(canonical) => {
                prepared.ui = Some(canonical);
                if let Some(net) = prepared.net.as_mut() {
                    net.ui_player = if slot < 4 { slot as u8 } else { 0 };
                }
                break;
            }
            Err(rejection) => {
                if index == 0 {
                    first_rejection = Some(rejection);
                }
            }
        }
    }
    (prepared, first_rejection)
}

/// `launch` after writing it as JSON and reading it back until the text no longer changes, so a replay, which reads
/// the written text, sees the same numbers the live session did.
fn settled(launch: LaunchContext) -> Result<LaunchContext, ConfigError> {
    let invalid = |problem: String| ConfigError::Invalid {
        field: "launch".into(),
        problem,
    };
    let mut text = serde_json::to_string(&launch).map_err(|e| invalid(e.to_string()))?;
    for _ in 0..4 {
        let back: LaunchContext =
            serde_json::from_str(&text).map_err(|e| invalid(e.to_string()))?;
        let again = serde_json::to_string(&back).map_err(|e| invalid(e.to_string()))?;
        if again == text {
            return Ok(back);
        }
        text = again;
    }
    Err(invalid("its numbers do not settle as JSON".into()))
}
