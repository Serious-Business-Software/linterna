//! The one session a host is playing (E4 rules 9 to 12 and 17): the only way a runner steps its session or replaces
//! it, so saving before cycling, playback never writing and replacements always relaunching hold on every host.

use super::{HostClock, LaunchDriver, ProfileStore};
use fixed::StateHash;
use game::launch::{END_SESSION, LaunchContext, PROFILE};
use game::profile::ScopeRecorder;
use game::session::{Session, SessionError};
use game::{Event, Game, Inputs};
use services::ServiceHost;

mod edit;
pub use edit::{LiveEdit, NoRerun, NoTools, RERUN_MAX_TICKS, RERUN_SLICE};

/// The session a host plays, with the launch driver that keeps its profile when the game uses launch contexts.
pub struct LiveSession<G: Game, S, C> {
    session: Session<G>,
    config: serde_json::Value,
    seed: u32,
    snapshot_every: u32,
    driver: Option<LaunchDriver<S, C>>,
    playback: bool,
    /// The entry of the session to start before the next tick.
    pending: Option<u32>,
    /// Ticks since the last restart check, and whether the next tick checks anyway (after a resume).
    since_check: u32,
    check_now: bool,
    /// When the host left the foreground (wall seconds), and whether a long background ended this session.
    background: Option<i64>,
    long_background: bool,
    cycled: bool,
    warnings: Vec<String>,
    /// The host services the game asks and hears from (HS); never in playback.
    services: Option<ServiceHost>,
    /// The session before the first live edit, and the re-run in progress, always at or before the live tick.
    before_edits: Option<Session<G>>,
    rerun: Option<Session<G>>,
}

/// The entry of the next session, if this tick's events end this one.
fn session_end(events: &[Event]) -> Option<u32> {
    let end = events.iter().rev().find(|e| e.kind == END_SESSION);
    end.map(|e| e.id)
}

impl<G: Game, S: ProfileStore, C: HostClock> LiveSession<G, S, C> {
    fn with(session: Session<G>, config: serde_json::Value, seed: u32, every: u32) -> Self {
        LiveSession {
            session,
            config,
            seed,
            snapshot_every: every,
            driver: None,
            playback: false,
            pending: None,
            since_check: 0,
            check_now: false,
            background: None,
            long_background: false,
            cycled: false,
            warnings: Vec::new(),
            services: None,
            before_edits: None,
            rerun: None,
        }
    }

    /// Live play: with a driver, the first session comes from `driver.next_launch(0)` and `seed` is ignored;
    /// without one the session is `config` and `seed` exactly as before.
    pub fn live(
        config: serde_json::Value,
        seed: u32,
        driver: Option<LaunchDriver<S, C>>,
        snapshot_every: u32,
    ) -> Result<Self, SessionError> {
        LiveSession::live_at(config, seed, driver, snapshot_every, 0)
    }

    /// [`LiveSession::live`] with the first session at `entry`, as a link asks (a page's `?entry=`): its launch
    /// context, and so its replay, records the entry. Later sessions start as usual. An entry other than 0 needs a
    /// driver (a game with launch contexts).
    pub fn live_at(
        config: serde_json::Value,
        seed: u32,
        driver: Option<LaunchDriver<S, C>>,
        snapshot_every: u32,
        entry: u32,
    ) -> Result<Self, SessionError> {
        if driver.is_none() && entry != 0 {
            return Err(SessionError::Config(format!(
                "entry {entry} needs a game with launch contexts"
            )));
        }
        let session = Session::from_json(config.clone(), seed, snapshot_every)?;
        let mut live = LiveSession::with(session, config, seed, snapshot_every);
        if let Some(driver) = driver {
            live.driver = Some(driver);
            live.session = live.launch(entry)?;
        }
        Ok(live)
    }

    /// A runner's start from a session it was handed: with a driver, a launched session on that session's config
    /// (its seed is ignored); without one, that session itself, replaced later on its own config and seed.
    pub fn from_session(
        session: Session<G>,
        driver: Option<LaunchDriver<S, C>>,
        snapshot_every: u32,
    ) -> Result<Self, SessionError> {
        LiveSession::from_session_at(session, driver, snapshot_every, 0)
    }

    /// [`LiveSession::from_session`] with the first session at `entry` (see [`LiveSession::live_at`]).
    pub fn from_session_at(
        session: Session<G>,
        driver: Option<LaunchDriver<S, C>>,
        snapshot_every: u32,
        entry: u32,
    ) -> Result<Self, SessionError> {
        let record = session.record();
        if driver.is_some() || entry != 0 {
            return LiveSession::live_at(record.config, record.seed, driver, snapshot_every, entry);
        }
        Ok(LiveSession::with(
            session,
            record.config,
            record.seed,
            snapshot_every,
        ))
    }

    /// The session, for a runner that hands it back when play ends.
    pub fn into_session(self) -> Session<G> {
        self.session
    }

    /// Playback of a recording: this session, never written, replaced or restarted.
    pub fn playback(session: Session<G>) -> Self {
        let mut live = LiveSession::with(session, serde_json::Value::Null, 0, 1);
        live.playback = true;
        live
    }

    fn launch(&mut self, entry: u32) -> Result<Session<G>, SessionError> {
        let Some(driver) = self.driver.as_mut() else {
            return Session::from_json(self.config.clone(), self.seed, self.snapshot_every);
        };
        let (seed, context) = driver.next_launch(entry);
        let every = self.snapshot_every;
        let failed = match Session::from_json_launched(
            self.config.clone(),
            seed,
            Some(context.clone()),
            every,
        ) {
            Ok(session) => return Ok(session),
            Err(e) if context.profile.is_some() => e,
            Err(e) => return Err(e),
        };
        // The game refused to start from the profile (one `read_profile` let through): start without it and, only
        // if that works, set the stored copy aside so the next save cannot overwrite the player's records.
        let bare = LaunchContext {
            profile: None,
            ..context
        };
        match Session::from_json_launched(self.config.clone(), seed, Some(bare), every) {
            Ok(session) => {
                driver.reject_profile(&failed.to_string());
                Ok(session)
            }
            Err(_) => Err(failed),
        }
    }

    /// Gives the game its host services: from the next tick on they get its requests, and their answers go into its
    /// inputs, one a tick. Playback keeps none, so watching a recording never opens a store.
    pub fn set_services(&mut self, services: Option<ServiceHost>) {
        self.services = services.filter(|_| !self.playback);
    }

    /// The game's host services, if it has any.
    pub fn services_mut(&mut self) -> Option<&mut ServiceHost> {
        self.services.as_mut()
    }

    /// What the services know for the screen, for `DrawCtx::services`.
    pub fn service_text(&self) -> Option<&dyn game::signal::ServiceText> {
        self.services
            .as_ref()
            .map(|s| s as &dyn game::signal::ServiceText)
    }

    /// What went wrong in the services since the last call, for the developer's log.
    pub fn take_service_problems(&mut self) -> Vec<String> {
        self.services
            .as_mut()
            .map_or_else(Vec::new, ServiceHost::problems)
    }

    /// The session was replaced or moved, so the services tell it everything again.
    fn retell(&mut self) {
        if let Some(services) = self.services.as_mut() {
            services.restarted();
        }
    }

    pub fn session(&self) -> &Session<G> {
        &self.session
    }

    /// The config the session runs on, which later ones start on; `null` in playback.
    pub fn config(&self) -> &serde_json::Value {
        &self.config
    }

    pub fn driver(&self) -> Option<&LaunchDriver<S, C>> {
        self.driver.as_ref()
    }

    pub fn driver_mut(&mut self) -> Option<&mut LaunchDriver<S, C>> {
        self.driver.as_mut()
    }

    /// Whether a restart at rest is due now (rule 11): checked once per second of game time and after a resume.
    fn restart_due(&mut self) -> bool {
        if !(self.check_now || self.since_check >= G::TICK_RATE.max(1)) {
            return false;
        }
        (self.check_now, self.since_check) = (false, 0);
        let Some(driver) = self.driver.as_mut() else {
            return false;
        };
        if !G::restartable(self.session.state()) {
            return false;
        }
        let started = self.session.launch().and_then(|l| l.date);
        let today = driver.clock_mut().today();
        self.long_background || (today.is_some() && today != started)
    }

    /// Starts the pending new session, if any (an END_SESSION or a due restart), before the host builds the next
    /// tick's inputs. Returns whether it started one; a second call does nothing.
    pub fn begin_tick(&mut self) -> bool {
        if self.playback || self.driver.is_none() {
            return false;
        }
        if self.pending.is_none() && self.restart_due() {
            self.pending = Some(0);
        }
        let Some(entry) = self.pending.take() else {
            return false;
        };
        match self.launch(entry) {
            Ok(session) => {
                (self.session, self.rerun) = (session, None);
                (self.long_background, self.since_check, self.cycled) = (false, 0, true);
                self.retell();
                true
            }
            Err(e) => {
                self.warnings.push(format!("new session not started: {e}"));
                false
            }
        }
    }

    /// Steps one tick: starts a pending session, steps, saves the profile if the tick emitted `PROFILE`, and keeps
    /// the last `END_SESSION` for the next tick. `session().events()` afterwards are this tick's.
    pub fn step(&mut self, inputs: &Inputs) -> StateHash {
        self.step_with(inputs, None)
    }

    /// Like [`LiveSession::step`], recording out-of-band profile scopes into `recorder`.
    pub fn step_profiled(&mut self, inputs: &Inputs, recorder: &mut ScopeRecorder) -> StateHash {
        self.step_with(inputs, Some(recorder))
    }

    fn step_with(&mut self, inputs: &Inputs, recorder: Option<&mut ScopeRecorder>) -> StateHash {
        self.begin_tick();
        let now_ms = self
            .services
            .as_ref()
            .map_or(0, |_| crate::services::now_ms());
        let mut inputs = *inputs;
        if let (None, Some(services)) = (inputs.signal, self.services.as_mut()) {
            inputs.signal = services.next(now_ms);
        }
        let hash = match recorder {
            Some(rec) => self.session.step_profiled(&inputs, rec),
            None => self.session.step(&inputs),
        };
        if let Some(services) = self.services.as_mut() {
            services.events(self.session.events(), now_ms);
        }
        self.since_check = self.since_check.saturating_add(1);
        if let Some(driver) = self.driver.as_mut().filter(|_| !self.playback) {
            let events = self.session.events();
            if events.iter().any(|e| e.kind == PROFILE) {
                driver.save_profile(G::profile(self.session.state()));
            }
            self.pending = session_end(events).or(self.pending);
        }
        hash
    }

    /// Replaces the session with a new one on `config` (a config reload or the web restart): relaunched with the
    /// latest profile for a launch game, as before for any other. Refused in playback.
    pub fn replace_config(&mut self, config: serde_json::Value) -> Result<(), SessionError> {
        if self.playback {
            return Err(SessionError::Config("a recording is playing".into()));
        }
        let old = std::mem::replace(&mut self.config, config);
        match self.launch(0) {
            Ok(session) => {
                self.session = session;
                self.restarted();
                Ok(())
            }
            Err(e) => {
                self.config = old;
                Err(e)
            }
        }
    }

    /// The session was replaced: nothing of the old one is pending, and the host and the services hear of it.
    fn restarted(&mut self) {
        (self.pending, self.rerun, self.cycled) = (None, None, true);
        (self.long_background, self.check_now, self.since_check) = (false, false, 0);
        self.retell();
    }

    /// Replaces the session with one loaded from a save; later sessions start on its config (and, without a
    /// driver, its seed). Refused in playback. With a driver (a launch game) the save must carry its launch context,
    /// and `Game::adopt_profile` gives the loaded state the host's profile first; its error refuses the load. A
    /// refused load keeps the running session. The store is neither read nor written.
    pub fn load(&mut self, mut session: Session<G>) -> Result<(), SessionError> {
        if self.playback {
            return Err(SessionError::Config("a recording is playing".into()));
        }
        if let Some(driver) = self.driver.as_ref() {
            if session.launch().is_none() {
                return Err(SessionError::Config(
                    "this save has no launch context, and this game needs one: it was made before saves kept the context, or outside a live host".into(),
                ));
            }
            let host = driver.host_profile();
            session
                .with_state(|state| G::adopt_profile(state, host))
                .map_err(SessionError::Config)?;
        } else {
            self.seed = session.seed();
        }
        self.config = session.config_json().clone();
        self.session = session;
        self.restarted();
        Ok(())
    }

    /// Puts the session at a recorded `tick` (`Session::seek`); the next step replaces the recorded future. The
    /// pending new session follows the tick seeked to: the `END_SESSION` that tick emitted, if any, as a step would
    /// have left it.
    pub fn seek(&mut self, tick: u32) -> Result<StateHash, SessionError> {
        let hash = self.session.seek(tick)?;
        if let Some(rerun) = self.rerun.as_mut().filter(|r| r.tick_index() > tick) {
            rerun.seek(tick)?;
        }
        self.retell();
        let live = self.driver.is_some() && !self.playback;
        self.pending = session_end(self.session.events()).filter(|_| live);
        Ok(hash)
    }

    /// The host left the foreground; a repeat keeps the first start.
    pub fn backgrounded(&mut self) {
        if let (None, Some(driver)) = (self.background, self.driver.as_mut()) {
            self.background = Some(driver.clock_mut().wall_secs());
        }
    }

    /// The host is back after `monotonic_secs` by its own clock. The background's length is the larger of that and
    /// the wall-clock difference (rule 12). Without a `backgrounded` first, only the services hear of it.
    pub fn foregrounded(&mut self, monotonic_secs: u64) {
        if let Some(services) = self.services.as_mut() {
            services.resumed(crate::services::now_ms());
        }
        let (Some(start), Some(driver)) = (self.background.take(), self.driver.as_mut()) else {
            return;
        };
        let wall = u64::try_from(driver.clock_mut().wall_secs().saturating_sub(start)).unwrap_or(0);
        if wall.max(monotonic_secs) >= u64::from(G::BACKGROUND_RESTART_SECS) {
            self.long_background = true;
        }
        self.check_now = true;
    }

    /// Whether a new session started since the last call, so the host resets per-session state.
    pub fn take_cycled(&mut self) -> bool {
        std::mem::take(&mut self.cycled)
    }

    /// Warnings since the last call, the driver's included.
    pub fn take_warnings(&mut self) -> Vec<String> {
        let mut warnings = std::mem::take(&mut self.warnings);
        if let Some(driver) = self.driver.as_mut() {
            warnings.extend(driver.take_warnings());
        }
        warnings
    }
}
