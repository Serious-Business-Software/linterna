//! The run loop (rule 8): one play of the game by its bots, from `init` to the first stop, without recording.

use crate::bot::{Bot, bot_seed, game_seed};
use crate::crank::{CrankIntent, Handle};
use crate::error::GoalsError;
use crate::file::{EventMatch, StopSpec};
use crate::resolve::ResolvedFile;
use crate::skill::Skilled;
use fixed::{Rng, StateHash};
use game::query::Condition;
use game::replay::GameReplay;
use game::session::Session;
use game::{Event, Game, Inputs};
use serde_json::Value;

/// How a run ended, with its seeds.
#[derive(Clone, Debug)]
pub struct RunOutcome {
    pub game_seed: u32,
    /// One per bot slot, in the file's `players` order.
    pub bot_seeds: Vec<u32>,
    /// The index of the stop that ended the run; `stops.len()` is the tick limit.
    pub stopped_by: u16,
    /// The tick index at which the stop matched.
    pub ticks: u32,
    pub final_hash: StateHash,
    /// The run's replay, when it was played with recording on (rule 19).
    pub replay: Option<GameReplay>,
}

/// What the run loop calls after each step, with the session and the inputs played.
pub type TickHook<'a, G> = dyn FnMut(&Session<G>, &Inputs) -> Result<(), GoalsError> + 'a;

/// A stop ready to check.
pub(crate) enum Stop {
    Event(EventMatch),
    Condition(Condition),
    RunEnd,
}

impl Stop {
    pub(crate) fn new(spec: &StopSpec) -> Result<Stop, GoalsError> {
        Ok(match spec {
            StopSpec::Event(m) => Stop::Event(m.clone()),
            StopSpec::Condition(text) => Stop::Condition(
                Condition::parse(text)
                    .map_err(|e| GoalsError::invalid("run.stops", e.to_string()))?,
            ),
            StopSpec::RunEnd => Stop::RunEnd,
        })
    }

    /// Whether the stop matches after the session's last step. `state` is the state's JSON, computed once per tick by
    /// the caller only when a condition is due (`tick % check_every == 0`).
    pub(crate) fn matches<G: Game>(
        &self,
        session: &Session<G>,
        state: Option<&Value>,
        run: u32,
    ) -> Result<bool, GoalsError> {
        Ok(match self {
            Stop::Event(m) => session.events().iter().any(|e| event_matches(m, e)),
            Stop::RunEnd => G::run_end(session.state()).is_some(),
            Stop::Condition(c) => match state {
                None => false,
                Some(state) => c.eval(state).map_err(|e| GoalsError::Condition {
                    run,
                    tick: session.tick_index(),
                    error: e.to_string(),
                })?,
            },
        })
    }
}

/// Whether event `e` matches `m`: the same kind, and the id and value when `m` names them.
pub fn event_matches(m: &EventMatch, e: &Event) -> bool {
    e.kind == m.kind && m.id.is_none_or(|id| id == e.id) && m.value.is_none_or(|v| v == e.value)
}

/// The state's JSON, for conditions and pointers.
pub(crate) fn state_json<G: Game>(session: &Session<G>, run: u32) -> Result<Value, GoalsError> {
    session.state_json().map_err(|e| GoalsError::Condition {
        run,
        tick: session.tick_index(),
        error: e.to_string(),
    })
}

/// Plays run `run` of profile `profile` with the candidate's config `config` (rule 8): every bot asked each tick on
/// the current state, its intent passed through its `Skilled`, the outputs stepped, then `hook` called with the
/// session and the inputs played, then the stops checked in file order and the tick limit last. With `recorded`, the
/// session records and the outcome holds its replay (snapshots every 60 ticks).
pub fn play<G: Game, B: Bot<G>>(
    file: &ResolvedFile,
    config: &Value,
    profile: u16,
    run: u32,
    recorded: bool,
    hook: &mut TickHook<'_, G>,
) -> Result<RunOutcome, GoalsError> {
    play_session::<G, B>(file, config, profile, run, recorded, hook).map(|(outcome, _)| outcome)
}

/// [`play`], also returning the session at the stop, for values read when the run ends.
pub(crate) fn play_session<G: Game, B: Bot<G>>(
    file: &ResolvedFile,
    config: &Value,
    profile: u16,
    run: u32,
    recorded: bool,
    hook: &mut TickHook<'_, G>,
) -> Result<(RunOutcome, Session<G>), GoalsError> {
    let parse = || {
        serde_json::from_value::<G::Config>(config.clone())
            .map_err(|e| GoalsError::invalid("config", e.to_string()))
    };
    let seed = game_seed(file.file.seed, run);
    let mut session = match recorded {
        true => Session::<G>::new(parse()?, seed, 60)
            .map_err(|e| GoalsError::invalid("config", e.to_string()))?,
        false => Session::<G>::unrecorded(parse()?, seed)
            .map_err(|e| GoalsError::invalid("config", e.to_string()))?,
    };
    let config = parse()?;
    let names: Vec<&String> = file.file.profiles.keys().collect();
    let mut players = Vec::new();
    for slot in &file.file.players {
        let p = match &slot.profile {
            Some(name) => names.iter().position(|n| *n == name).unwrap_or(0),
            None => usize::from(profile),
        };
        let seed = bot_seed(file.file.seed, run, slot.slot);
        let bot = B::start(&config, session.state(), slot.slot);
        let skill_rng = Rng::with_stream(seed, u32::from(slot.slot) + 4);
        let skilled = Skilled::new(&file.profiles[p], file.tick_rate, skill_rng);
        players.push((
            slot.slot,
            seed,
            bot,
            Rng::with_stream(seed, u32::from(slot.slot)),
            skilled,
        ));
    }
    let stops = file
        .file
        .run
        .stops
        .iter()
        .map(Stop::new)
        .collect::<Result<Vec<_>, _>>()?;
    let conditions = stops.iter().any(|s| matches!(s, Stop::Condition(_)));
    let every = file.file.run.check_every.max(1);
    let mut handle = Handle::default();
    let stopped_by = loop {
        let tick = session.tick_index();
        let mut inputs = Inputs::default();
        let mut crank = CrankIntent::default();
        for (slot, _, bot, rng, skilled) in &mut players {
            let played = skilled.play(tick, bot.intent(session.state(), tick, rng));
            inputs.players[usize::from(*slot)] = played.player;
            inputs.aim[usize::from(*slot)] = played.aim;
            if *slot == 0 {
                crank = played.crank;
            }
        }
        inputs.crank = G::CRANK.then(|| handle.step(crank));
        session.step(&inputs);
        hook(&session, &inputs)?;
        let tick = session.tick_index();
        let json = match conditions && tick.is_multiple_of(every) {
            true => Some(state_json(&session, run)?),
            false => None,
        };
        let mut hit = None;
        for (i, stop) in stops.iter().enumerate() {
            if stop.matches(&session, json.as_ref(), run)? {
                hit = Some(i);
                break;
            }
        }
        match hit {
            Some(i) => break i,
            None if tick >= file.max_ticks => break stops.len(),
            None => {}
        }
    };
    let outcome = RunOutcome {
        game_seed: seed,
        bot_seeds: players.iter().map(|p| p.1).collect(),
        stopped_by: stopped_by as u16,
        ticks: session.tick_index(),
        final_hash: session.hash(),
        replay: recorded.then(|| session.record()),
    };
    Ok((outcome, session))
}
