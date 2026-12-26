//! Debugging a run from a test: a [`Bot`] plays a [`Session`], a [`Trace`] keeps each tick's hash, watched fields and
//! events, [`diff_runs`] names the first tick two traces differ, and [`compare_runs`] runs two sessions in lockstep.

use crate::overrides::apply_patches;
use crate::prelude::*;
use crate::replay::EventRecord;
use crate::session::{Session, SessionError};
use crate::state_diff::{Change, MAX_DIFF_ENTRIES, StateDiff, diff};
use crate::{Game, Inputs};
use fixed::StateHash;
use serde::Serialize;
use serde_json::Value;

/// A player that reads the public state and sends ordinary inputs. Any `FnMut(&State) -> Inputs` is one.
pub trait Bot<G: Game> {
    fn input(&mut self, state: &G::State) -> Inputs;
}

impl<G: Game, F: FnMut(&G::State) -> Inputs> Bot<G> for F {
    fn input(&mut self, state: &G::State) -> Inputs {
        self(state)
    }
}

/// What one tick left: its hash, the watched fields (`None` where a pointer names nothing) and its events.
#[derive(Clone, Debug, PartialEq)]
pub struct TickTrace {
    pub tick: u32,
    pub hash: StateHash,
    pub watched: Vec<Option<Value>>,
    pub events: Vec<EventRecord>,
}

/// A run's ticks, in order. Watches are JSON pointers into the state (`/score`, `/player/x`).
#[derive(Clone, Debug, Default)]
pub struct Trace {
    pub watches: Vec<String>,
    pub ticks: Vec<TickTrace>,
}

fn hex(h: StateHash) -> String {
    format!("{:08x}{:08x}", h.a, h.b)
}

impl Trace {
    pub fn new(watches: &[&str]) -> Trace {
        let watches = watches.iter().map(|w| w.to_string()).collect();
        Trace {
            watches,
            ticks: Vec::new(),
        }
    }

    /// Appends the session's current tick: call it after each step.
    pub fn record<G: Game>(&mut self, session: &Session<G>) {
        let json = if self.watches.is_empty() {
            None
        } else {
            session.state_json().ok()
        };
        let at = |w: &String| json.as_ref().and_then(|j| j.pointer(w).cloned());
        self.ticks.push(TickTrace {
            tick: session.tick_index(),
            hash: session.hash(),
            watched: self.watches.iter().map(at).collect(),
            events: session.events().iter().map(EventRecord::from).collect(),
        });
    }

    /// Steps `session` `ticks` times with `bot`'s inputs, recording each tick.
    pub fn run<G: Game>(&mut self, session: &mut Session<G>, bot: &mut impl Bot<G>, ticks: u32) {
        for _ in 0..ticks {
            let inputs = bot.input(session.state());
            session.step(&inputs);
            self.record(session);
        }
    }

    /// The first tick that emitted an event of `kind` (and `id`, if given).
    pub fn first_event(&self, kind: &str, id: Option<u32>) -> Option<u32> {
        let hit = |e: &EventRecord| e.kind == kind && id.is_none_or(|i| e.id == i);
        self.ticks
            .iter()
            .find(|t| t.events.iter().any(hit))
            .map(|t| t.tick)
    }
}

/// Where two traces first differ (`first_divergent_tick` is `None` when they never do) and what the watches and events
/// were there. A hash that differs while no watch does means the difference is in a field you did not watch.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct RunDiff {
    pub first_divergent_tick: Option<u32>,
    pub hash_a: String,
    pub hash_b: String,
    pub fields: Vec<Change>,
    pub events_a: Vec<EventRecord>,
    pub events_b: Vec<EventRecord>,
    pub lengths: (usize, usize),
}

impl RunDiff {
    /// One paragraph an assert message or a log can carry.
    pub fn summary(&self) -> String {
        let Some(t) = self.first_divergent_tick else {
            return format!("runs match over {} ticks", self.lengths.0);
        };
        let fields = serde_json::to_string(&self.fields).unwrap_or_default();
        let (a, b) = (&self.events_a, &self.events_b);
        let hashes = (&self.hash_a, &self.hash_b);
        format!(
            "runs diverge at tick {t}: hashes {hashes:?}, fields {fields}, events a {a:?} b {b:?}"
        )
    }
}

/// Compares two traces (recorded with the same watches) tick by tick.
pub fn diff_runs(a: &Trace, b: &Trace) -> RunDiff {
    let mut out = RunDiff {
        lengths: (a.ticks.len(), b.ticks.len()),
        ..RunDiff::default()
    };
    let at = a.ticks.iter().zip(&b.ticks).find(|(x, y)| x != y);
    if let Some((x, y)) = at {
        out.first_divergent_tick = Some(x.tick);
        (out.hash_a, out.hash_b) = (hex(x.hash), hex(y.hash));
        let pairs = a.watches.iter().zip(x.watched.iter().zip(&y.watched));
        let change = |(w, (p, q)): (&String, (&Option<Value>, &Option<Value>))| Change {
            pointer: w.clone(),
            base: p.clone(),
            branch: q.clone(),
        };
        out.fields = pairs.filter(|(_, (p, q))| p != q).map(change).collect();
        (out.events_a, out.events_b) = (x.events.clone(), y.events.clone());
    } else if out.lengths.0 != out.lengths.1 {
        let longer = if out.lengths.0 > out.lengths.1 { a } else { b };
        out.first_divergent_tick = longer
            .ticks
            .get(out.lengths.0.min(out.lengths.1))
            .map(|t| t.tick);
    }
    out
}

/// The first tick two lockstep runs differ, with the whole-state difference there.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Divergence {
    pub tick: u32,
    pub hash_a: String,
    pub hash_b: String,
    pub state: StateDiff,
    pub events_a: Vec<EventRecord>,
    pub events_b: Vec<EventRecord>,
}

/// Runs `a` and `b` for up to `ticks` ticks, each with its own bot, and stops at the first tick whose hash or events
/// differ, leaving both sessions there. `None` means they matched throughout. No watches needed: the state diff covers
/// every field.
pub fn compare_runs<G: Game>(
    a: &mut Session<G>,
    bot_a: &mut impl Bot<G>,
    b: &mut Session<G>,
    bot_b: &mut impl Bot<G>,
    ticks: u32,
) -> Result<Option<Divergence>, SessionError> {
    let events = |s: &Session<G>| s.events().iter().map(EventRecord::from).collect::<Vec<_>>();
    for _ in 0..ticks {
        let (ia, ib) = (bot_a.input(a.state()), bot_b.input(b.state()));
        a.step(&ia);
        b.step(&ib);
        let (events_a, events_b) = (events(a), events(b));
        if a.hash() != b.hash() || events_a != events_b {
            let state = diff(
                &a.state_json()?,
                &b.state_json()?,
                &[],
                &[],
                MAX_DIFF_ENTRIES,
            );
            let (hash_a, hash_b) = (hex(a.hash()), hex(b.hash()));
            return Ok(Some(Divergence {
                tick: a.tick_index(),
                hash_a,
                hash_b,
                state,
                events_a,
                events_b,
            }));
        }
    }
    Ok(None)
}

/// A session at tick 0 from `config` with `patches` applied first (see [`apply_patches`]): the way to run one
/// variation of a level or config without editing a file.
pub fn session_with<G: Game>(
    config: &G::Config,
    patches: &[String],
    seed: u32,
) -> Result<Session<G>, SessionError> {
    let mut json = serde_json::to_value(config).map_err(|e| SessionError::Config(e.to_string()))?;
    apply_patches(&mut json, patches).map_err(|e| SessionError::Config(e.to_string()))?;
    Session::from_json(json, seed, 60)
}
