//! A data-driven finite state machine with guarded transitions, hooks and bounded history.

use std::fmt;
use std::sync::Arc;

use game::StateHasher;
use serde::{Deserialize, Serialize};

// Shared, thread-safe closures make a machine definition plain data: it is `Clone`, and it is
// `Send + Sync` whenever its states and events are, so it can live in a `static`.
type Guard<C> = Arc<dyn Fn(&C) -> bool + Send + Sync>;
type Hook<C> = Arc<dyn Fn(&mut C) + Send + Sync>;

struct Rule<S, E, C> {
    from: S,
    event: E,
    to: S,
    guard: Option<Guard<C>>,
}

impl<S: Clone, E: Clone, C> Clone for Rule<S, E, C> {
    fn clone(&self) -> Self {
        Self {
            from: self.from.clone(),
            event: self.event.clone(),
            to: self.to.clone(),
            guard: self.guard.clone(),
        }
    }
}

/// One transition that happened, with the tick it happened at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransitionRecord<S, E> {
    pub from: S,
    pub to: S,
    pub event: E,
    pub at_tick: u64,
}

/// Why an event did not fire a transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransitionError<S, E> {
    /// No rule for this state and event exists, or every matching guard refused.
    NoTransition { state: S, event: E },
}

impl<S: fmt::Debug, E: fmt::Debug> fmt::Display for TransitionError<S, E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TransitionError::NoTransition { state, event } => {
                write!(f, "no transition from {state:?} for event {event:?}")
            }
        }
    }
}

impl<S: fmt::Debug, E: fmt::Debug> std::error::Error for TransitionError<S, E> {}

/// The per-agent runtime of a [`StateMachine`]. It is the part that is serialized and hashed.
///
/// ```
/// use ai::{MachineState, StateMachine};
///
/// #[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
/// enum Mode { Idle, Busy }
/// #[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
/// enum Event { Start }
///
/// let machine = StateMachine::<Mode, Event, ()>::new()
///     .transition(Mode::Idle, Event::Start, Mode::Busy);
/// let mut runtime = machine.start(Mode::Idle);
/// machine.send(&mut runtime, Event::Start, &mut ()).unwrap();
/// assert_eq!(runtime.state(), Mode::Busy);
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineState<S, E> {
    state: S,
    ticks_in_state: u32,
    total_ticks: u64,
    history_limit: u32,
    history: Vec<TransitionRecord<S, E>>,
}

impl<S, E> MachineState<S, E> {
    /// The current state.
    pub fn state(&self) -> S
    where
        S: Copy,
    {
        self.state
    }

    /// Ticks spent in the current state since the last transition.
    pub fn ticks_in_state(&self) -> u32 {
        self.ticks_in_state
    }

    /// Total ticks advanced through [`tick`](Self::tick).
    pub fn total_ticks(&self) -> u64 {
        self.total_ticks
    }

    /// The newest transitions first removed, at most this many records are kept.
    pub fn history_limit(&self) -> u32 {
        self.history_limit
    }

    /// Changes the history bound, dropping the oldest records when it shrinks.
    pub fn set_history_limit(&mut self, limit: u32) {
        self.history_limit = limit;
        self.trim_history();
    }

    /// The retained transitions, oldest first.
    pub fn history(&self) -> &[TransitionRecord<S, E>] {
        &self.history
    }

    /// Advances the state clock by one tick.
    pub fn tick(&mut self) {
        self.total_ticks = self.total_ticks.saturating_add(1);
        self.ticks_in_state = self.ticks_in_state.saturating_add(1);
    }

    fn trim_history(&mut self) {
        let limit = self.history_limit as usize;
        if self.history.len() > limit {
            let remove = self.history.len() - limit;
            self.history.drain(..remove);
        }
    }
}

impl<S: Serialize, E: Serialize> MachineState<S, E> {
    /// Folds the runtime into a [`StateHasher`]. The machine definition is not part of the hash.
    #[allow(clippy::should_implement_trait)]
    pub fn hash(&self, h: &mut StateHasher) {
        hash_json(&self.state, h);
        h.write_u32(self.ticks_in_state);
        h.write_u32(self.total_ticks as u32);
        h.write_u32((self.total_ticks >> 32) as u32);
        h.write_u32(self.history_limit);
        h.write_u32(self.history.len() as u32);
        for record in &self.history {
            hash_json(&record.from, h);
            hash_json(&record.to, h);
            hash_json(&record.event, h);
            h.write_u32(record.at_tick as u32);
            h.write_u32((record.at_tick >> 32) as u32);
        }
    }
}

pub(crate) fn hash_json<T: Serialize + ?Sized>(value: &T, h: &mut StateHasher) {
    let bytes = serde_json::to_vec(value).unwrap_or_default();
    h.write_u32(bytes.len() as u32);
    for chunk in bytes.chunks(4) {
        let mut word = [0u8; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        h.write_u32(u32::from_le_bytes(word));
    }
}

/// A finite state machine definition. Build it once and share it; each agent owns a
/// [`MachineState`] for the same machine.
///
/// Guards run in insertion order and the first matching rule wins. Enter hooks run after
/// the state changes, exit hooks before it, and a self transition runs both and resets the
/// time in state.
///
/// Guards and hooks must be `Send + Sync`, so a machine is `Clone` (clones share the closures)
/// and is `Send + Sync` whenever `S` and `E` are. Keep one in a `static` with
/// [`std::sync::LazyLock`] and every agent can use it.
pub struct StateMachine<S, E, C> {
    rules: Vec<Rule<S, E, C>>,
    enters: Vec<(S, Hook<C>)>,
    exits: Vec<(S, Hook<C>)>,
    history_limit: u32,
}

impl<S: Clone, E: Clone, C> Clone for StateMachine<S, E, C> {
    fn clone(&self) -> Self {
        Self {
            rules: self.rules.clone(),
            enters: self.enters.clone(),
            exits: self.exits.clone(),
            history_limit: self.history_limit,
        }
    }
}

impl<S, E, C> Default for StateMachine<S, E, C> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S, E, C> StateMachine<S, E, C> {
    /// An empty machine with a history bound of 16.
    pub fn new() -> Self {
        Self {
            rules: Vec::new(),
            enters: Vec::new(),
            exits: Vec::new(),
            history_limit: 16,
        }
    }

    /// Sets how many transition records each runtime keeps for debugging.
    pub fn with_history_limit(mut self, limit: u32) -> Self {
        self.history_limit = limit;
        self
    }

    /// Adds an unconditional transition.
    pub fn transition(mut self, from: S, event: E, to: S) -> Self {
        self.rules.push(Rule {
            from,
            event,
            to,
            guard: None,
        });
        self
    }

    /// Adds a transition that fires only when `guard` returns true.
    pub fn transition_if(
        mut self,
        from: S,
        event: E,
        to: S,
        guard: impl Fn(&C) -> bool + Send + Sync + 'static,
    ) -> Self {
        self.rules.push(Rule {
            from,
            event,
            to,
            guard: Some(Arc::new(guard)),
        });
        self
    }

    /// Runs `hook` after entering `state`.
    pub fn on_enter(mut self, state: S, hook: impl Fn(&mut C) + Send + Sync + 'static) -> Self {
        self.enters.push((state, Arc::new(hook)));
        self
    }

    /// Runs `hook` before leaving `state`.
    pub fn on_exit(mut self, state: S, hook: impl Fn(&mut C) + Send + Sync + 'static) -> Self {
        self.exits.push((state, Arc::new(hook)));
        self
    }

    /// Creates the runtime for one agent in `initial`.
    pub fn start(&self, initial: S) -> MachineState<S, E> {
        MachineState {
            state: initial,
            ticks_in_state: 0,
            total_ticks: 0,
            history_limit: self.history_limit,
            history: Vec::new(),
        }
    }
}

impl<S, E, C> StateMachine<S, E, C>
where
    S: Copy + PartialEq + fmt::Debug,
    E: Copy + PartialEq + fmt::Debug,
{
    /// Fires the first matching transition for `event`, or returns an error without changing
    /// the runtime.
    pub fn send(
        &self,
        runtime: &mut MachineState<S, E>,
        event: E,
        ctx: &mut C,
    ) -> Result<TransitionRecord<S, E>, TransitionError<S, E>> {
        let from = runtime.state;
        let rule = self.rules.iter().find(|rule| {
            rule.from == from
                && rule.event == event
                && rule.guard.as_ref().is_none_or(|guard| guard(ctx))
        });
        let Some(rule) = rule else {
            return Err(TransitionError::NoTransition { state: from, event });
        };

        for (state, hook) in &self.exits {
            if *state == from {
                hook(ctx);
            }
        }
        runtime.state = rule.to;
        runtime.ticks_in_state = 0;
        for (state, hook) in &self.enters {
            if *state == rule.to {
                hook(ctx);
            }
        }

        let record = TransitionRecord {
            from,
            to: rule.to,
            event,
            at_tick: runtime.total_ticks,
        };
        runtime.history.push(record);
        runtime.trim_history();
        Ok(record)
    }
}

impl<S: Serialize, E: Serialize> game::HashState for MachineState<S, E> {
    fn hash(&self, h: &mut StateHasher) {
        MachineState::hash(self, h);
    }
}
