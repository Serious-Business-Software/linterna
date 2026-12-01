//! The engine: open sessions over registered games and run commands against them.

use crate::overrides::apply_overrides;
use crate::pointer::lookup;
use crate::{
    AgentError, Command, DynSession, ErrorCode, GameEntry, GameInfo, MAX_SEEK_TICK, MAX_STEP_TICKS,
    Registry, Response, StepInputs,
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
}

impl Engine {
    pub fn new(registry: Registry) -> Engine {
        Engine {
            registry,
            sessions: Vec::new(),
            next_id: 1,
        }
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
            } => self.open(&game, seed, config, &sets),
            Command::Step {
                session,
                ticks,
                inputs,
            } => self.step(&session, ticks, &inputs, progress),
            Command::Seek { session, tick } => {
                self.index_of(&session)?;
                if tick > MAX_SEEK_TICK {
                    let message = format!("seek to tick {tick} is over the limit {MAX_SEEK_TICK}");
                    return Err(error(ErrorCode::Limit, message));
                }
                let hash = self.session_mut(&session)?.seek(tick)?;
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
            Command::Capture { .. }
            | Command::Fork { .. }
            | Command::Save { .. }
            | Command::Load { .. }
            | Command::Verify { .. } => Err(error(ErrorCode::Io, "not implemented yet".into())),
        }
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
        let id = format!("s{}", self.next_id);
        self.next_id += 1;
        let response = Response::Opened {
            session: id.clone(),
            tick: session.tick(),
            hash: session.hash().to_hex(),
        };
        self.sessions.push((id, session));
        Ok(response)
    }

    /// Runs `ticks` ticks, gathering every event. A cancel stops before the next tick, leaving the session at the
    /// whole tick reached with its recorded inputs matching its hashes.
    fn step(
        &mut self,
        id: &str,
        ticks: u32,
        inputs: &StepInputs,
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
        let mut events = Vec::new();
        for done in 0..ticks {
            if progress.cancelled() {
                let message = format!(
                    "cancelled at tick {} after {done} of {ticks} ticks",
                    s.tick()
                );
                return Err(error(ErrorCode::Cancelled, message));
            }
            let input = match inputs {
                StepInputs::Hold(held) => held,
                StepInputs::PerTick(list) => &list[done as usize],
            };
            s.step(input);
            events.extend(s.last_events());
            if (done + 1).is_multiple_of(REPORT_EVERY) {
                progress.report(done + 1, ticks);
            }
        }
        if ticks == 0 || !ticks.is_multiple_of(REPORT_EVERY) {
            progress.report(ticks, ticks);
        }
        Ok(Response::Stepped {
            tick: s.tick(),
            hash: s.hash().to_hex(),
            events,
        })
    }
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
