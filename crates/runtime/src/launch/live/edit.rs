//! Config edits to the running game (on-demand tools contract, rules 8 and 14 to 16): the game takes the new tuning
//! into its state, or its recorded inputs run again on the new config, or it restarts at tick 0. The host edits
//! between ticks, once it has read the last tick's events.

use super::super::{HostClock, ProfileStore};
use super::{LiveSession, session_end};
use crate::config::{ConfigWatch, same_config};
use game::Game;
use game::launch::LaunchContext;
use game::session::{Session, SessionError};
use serde_json::Value;
use std::time::Duration;

/// A re-run stops for the frame at the first tick that ends this long after the slice began.
pub const RERUN_SLICE: Duration = Duration::from_millis(8);
/// The longest session, in ticks, that is re-run; a longer one restarts.
pub const RERUN_MAX_TICKS: u32 = 36_000;

/// What a config edit did to the running game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveEdit {
    /// The session already ran on this config. A re-run in progress was dropped.
    Unchanged,
    /// The game took it ([`Game::retune`]) and plays on from this tick, in a resumed session. The host keeps its
    /// clock, plans, services and UI as they are and closes an open rewind bar.
    Retuned,
    /// A re-run started. The host steps it with [`LiveSession::advance_rerun`] and runs no live tick until it is done.
    Rerunning,
    /// The game restarted at tick 0, for this reason.
    Restarted(NoRerun),
}

/// Why a session restarts instead of running again (rule 15).
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NoRerun {
    #[error("the game went on from a save or a live edit, so its earlier inputs are gone")]
    Resumed,
    #[error("the game's state was changed directly")]
    Edited,
    #[error("the game uses host services")]
    Services,
    #[error("the game has run for more than {RERUN_MAX_TICKS} ticks")]
    TooLong,
}

/// Why no tool opens on the running game (rule 17). An online match has no `LiveSession`, so no tool either.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NoTools {
    #[error("a recording is playing")]
    Playback,
    #[error("the game was started without a config file (Play::config_file)")]
    NoConfigFile,
}

impl<G: Game, S: ProfileStore, C: HostClock> LiveSession<G, S, C> {
    /// Why a tool may not open, or `None` when it may. `watch` is the window's config file, if it has one.
    pub fn no_tools(&self, watch: Option<&ConfigWatch>) -> Option<NoTools> {
        if self.playback {
            return Some(NoTools::Playback);
        }
        let file = watch.and_then(ConfigWatch::path);
        file.is_none().then_some(NoTools::NoConfigFile)
    }

    /// Whether the game accepts `config`, with this session's seed, context and packs (rule 8). Nothing changes.
    pub fn check_config(&self, config: &Value) -> Result<(), SessionError> {
        self.open(config, self.tool_context()).map(|_| ())
    }

    /// Tries `config` while a control is being dragged: `true` if the game took it with [`Game::retune`], and
    /// `false`, with nothing changed, if it does not retune. An error is the game's reason for refusing the config,
    /// and changes nothing.
    pub fn try_config(&mut self, config: Value) -> Result<bool, SessionError> {
        let opened = self.open(&config, self.tool_context())?;
        Ok(self.retune(opened, config).is_none())
    }

    /// Puts a finished edit's `config` into effect. An error is the game's reason for refusing it; the session, the
    /// config and a re-run in progress then stay as they were.
    pub fn edit_config(&mut self, config: Value) -> Result<LiveEdit, SessionError> {
        if !self.playback && same_config::<G>(&config, self.session.config_json()) {
            (self.config, self.rerun) = (config, None);
            return Ok(LiveEdit::Unchanged);
        }
        let no_rerun = self.no_rerun();
        let context = match no_rerun {
            Some(_) => self.restart_context(),
            None => self.tool_context(),
        };
        let opened = self.open(&config, context)?;
        let Some(opened) = self.retune(opened, config.clone()) else {
            return Ok(LiveEdit::Retuned);
        };
        self.config = config;
        Ok(match no_rerun {
            Some(why) => {
                self.take_over(opened);
                self.restarted();
                LiveEdit::Restarted(why)
            }
            None => {
                self.rerun = Some(opened);
                LiveEdit::Rerunning
            }
        })
    }

    /// Restarts at tick 0 on [`LiveSession::config`], keeping the session's seed, date, entry and packs, with the
    /// player's latest profile. Also ends a re-run in progress.
    pub fn restart(&mut self) -> Result<(), SessionError> {
        let context = self.restart_context();
        let opened = self.open(&self.config, context)?;
        match self.rerun {
            Some(_) => self.take_over(opened),
            None => self.session = opened,
        }
        self.restarted();
        Ok(())
    }

    /// The ticks a re-run in progress has done, and all it has to do.
    pub fn rerun(&self) -> Option<[u32; 2]> {
        let rerun = self.rerun.as_ref()?;
        Some([rerun.tick_index(), self.session.tick_index()])
    }

    /// Steps the re-run for one frame: at least one tick, then until [`RERUN_SLICE`] has passed by `now`, a clock
    /// that only goes forward. `true` once it took the live session's place, at the tick it started from or at an
    /// earlier `END_SESSION`, which leaves the new session pending; [`LiveSession::take_cycled`] then reports it.
    /// Its events reach neither the driver nor the services.
    pub fn advance_rerun(&mut self, mut now: impl FnMut() -> Duration) -> bool {
        let Some(mut rerun) = self.rerun.take() else {
            return false;
        };
        let (began, mut end) = (now(), None);
        while let Some(inputs) = self.rerun_inputs(&rerun) {
            rerun.step(&inputs);
            end = session_end(rerun.events()).filter(|_| self.driver.is_some());
            if end.is_some() {
                break;
            }
            let more = self.rerun_inputs(&rerun).is_some();
            if more && now().saturating_sub(began) >= RERUN_SLICE {
                self.rerun = Some(rerun);
                return false;
            }
        }
        self.take_over(rerun);
        (self.pending, self.cycled) = (end, true);
        true
    }

    /// The live session's inputs for the re-run's next tick, up to the tick the live session is at.
    fn rerun_inputs(&self, rerun: &Session<G>) -> Option<game::Inputs> {
        let next = rerun.tick_index();
        let left = next < self.session.tick_index();
        left.then(|| self.session.recorded_inputs()[next as usize])
    }

    /// The session as it was before the first live edit, for its replay and to compare with, until
    /// [`LiveSession::forget_before_edits`].
    pub fn before_edits(&self) -> Option<&Session<G>> {
        self.before_edits.as_ref()
    }

    /// Drops [`LiveSession::before_edits`], as when the tool closes.
    pub fn forget_before_edits(&mut self) {
        self.before_edits = None;
    }

    fn no_rerun(&self) -> Option<NoRerun> {
        let tick = self.session.tick_index();
        if self.session.is_resumed() {
            Some(NoRerun::Resumed)
        } else if self.session.edited_at().is_some_and(|at| at <= tick) {
            Some(NoRerun::Edited)
        } else if self.services.is_some() {
            Some(NoRerun::Services)
        } else {
            (tick > RERUN_MAX_TICKS).then_some(NoRerun::TooLong)
        }
    }

    /// The session's launch context, with the player's latest profile when a resumed session has dropped its own.
    fn tool_context(&self) -> Option<LaunchContext> {
        let mut context = self.session.launch()?.clone();
        if let Some(driver) = self.driver.as_ref().filter(|_| self.session.is_resumed()) {
            context.profile = driver.profile().cloned();
        }
        Some(context)
    }

    /// The session's launch context for a new start: the player's latest profile and the filled save slots now.
    fn restart_context(&mut self) -> Option<LaunchContext> {
        let context = self.session.launch()?.clone();
        Some(match self.driver.as_mut() {
            Some(driver) => driver.renew(context),
            None => context,
        })
    }

    /// A session at tick 0 on `config` with the running one's seed and packs. Opening it is the check of the config.
    fn open(
        &self,
        config: &Value,
        context: Option<LaunchContext>,
    ) -> Result<Session<G>, SessionError> {
        if self.playback {
            return Err(SessionError::Config("a recording is playing".into()));
        }
        let (seed, content) = (self.session.seed(), self.session.content().clone());
        Session::from_json_in(config.clone(), seed, context, content, self.snapshot_every)
    }

    /// Offers `config`, which `opened` was opened on, to the game with a copy of its state. Gives `opened` back,
    /// with nothing changed, when the game does not take it.
    fn retune(&mut self, opened: Session<G>, config: Value) -> Option<Session<G>> {
        let mut state = self.session.state().clone();
        let taken = serde_json::from_value::<G::Config>(config.clone())
            .is_ok_and(|config| G::retune(&mut state, &config));
        if !taken {
            return Some(opened);
        }
        self.take_over(opened.resumed_at(self.session.tick_index(), state));
        self.config = config;
        None
    }

    /// Puts an edited session in the live one's place, keeping the one before the first edit.
    fn take_over(&mut self, session: Session<G>) {
        let old = std::mem::replace(&mut self.session, session);
        self.before_edits.get_or_insert(old);
        self.rerun = None;
    }
}
