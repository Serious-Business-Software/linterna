//! The per-tick context and the ordered state hasher.

use crate::prelude::*;
use crate::probe::ProbeLog;
use crate::profile::{ScopeRecorder, ScopeRecorderInner, run_attached, run_scope};
use crate::{EventPosition, EventPosition3d, EventPositions, EventPositions3d};
use content::ContentSet;
use fixed::{Fx, StateHash, WorldPos, WorldPos3, mix32};

/// A notable thing that happened during a tick: what (`kind`), who or where (`id`) and a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub kind: &'static str,
    pub id: u32,
    pub value: i32,
}

#[derive(Clone, Default)]
pub(crate) struct TickEvents {
    pub events: Vec<Event>,
    pub positions: EventPositions,
    pub positions_3d: EventPositions3d,
}

/// One tick's random numbers (see [`TickCtx::randomness`]).
#[derive(Clone, Copy, Debug)]
pub struct Randomness {
    seed: u32,
    tick: u32,
}

impl Randomness {
    pub fn rand(&self, stream: u32, id: u32) -> u32 {
        fixed::rand(self.seed, self.tick, id, stream)
    }
}

/// What a game may use besides its own state during a tick: the tick number, stateless random
/// numbers, the session's content packs and an event log.
pub struct TickCtx {
    seed: u32,
    tick: u32,
    output: TickEvents,
    profiler: Option<Box<ScopeRecorderInner>>,
    probes: Option<ProbeLog>,
    /// The session's content; `None` stands for the empty set, so a tick without content allocates nothing.
    content: Option<ContentSet>,
    /// Presentation-only lines from mods: never hashed, recorded or replayed (contract rule 24).
    mod_logs: Vec<(usize, String)>,
    drops_asks: bool,
}

impl TickCtx {
    pub fn new(seed: u32, tick: u32) -> TickCtx {
        TickCtx {
            seed,
            tick,
            output: TickEvents::default(),
            profiler: None,
            probes: None,
            content: None,
            mod_logs: Vec::new(),
            drops_asks: false,
        }
    }

    // An unrecorded session replaces the last tick's output on every
    // step. Keep small buffers through quiet ticks, but shed large bursts.
    // Position maps always start empty, with indices relative to this tick.
    pub(crate) fn reuse_events(&mut self, last: &mut TickEvents) {
        if last.events.capacity() <= 64 {
            self.output.events = core::mem::take(&mut last.events);
            self.output.events.clear();
        }
    }

    /// This context with the session's content set.
    pub fn with_content(mut self, content: ContentSet) -> TickCtx {
        self.content = (!content.is_empty()).then_some(content);
        self
    }

    /// The session's content packs: the empty set unless the session was given some.
    pub fn content(&self) -> &ContentSet {
        self.content.as_ref().unwrap_or(ContentSet::empty_ref())
    }

    /// A presentation-only line from the mod in `slot` (contract rule 24): kept beside the events for hosts and
    /// agents, never hashed, recorded or replayed.
    pub fn mod_log(&mut self, slot: usize, line: String) {
        self.mod_logs.push((slot, line));
    }

    /// The mod log lines of this tick so far.
    pub fn mod_logs(&self) -> &[(usize, String)] {
        &self.mod_logs
    }

    /// Leaves out everything that leaves the game for good from here on: requests to host services (an event whose
    /// kind starts with `ask.`), and achievements and scores.
    pub(crate) fn drop_asks(&mut self) {
        self.drops_asks = true;
    }

    pub(crate) fn at_seed_tick(&mut self, seed: u32, tick: u32, run: impl FnOnce(&mut Self)) {
        struct Restore<'a> {
            outer: &'a mut Option<Box<ScopeRecorderInner>>,
            outer_probes: &'a mut Option<ProbeLog>,
            inner: TickCtx,
        }
        impl Drop for Restore<'_> {
            fn drop(&mut self) {
                *self.outer = self.inner.profiler.take();
                *self.outer_probes = self.inner.probes.take();
            }
        }
        let mut inner = Self::new(seed, tick);
        inner.profiler = self.profiler.take();
        inner.probes = self.probes.take();
        inner.content = self.content.clone();
        inner.drops_asks = self.drops_asks;
        let mut guard = Restore {
            outer: &mut self.profiler,
            outer_probes: &mut self.probes,
            inner,
        };
        run(&mut guard.inner);
        let mut output = core::mem::take(&mut guard.inner.output);
        let mut logs = core::mem::take(&mut guard.inner.mod_logs);
        drop(guard);
        self.mod_logs.append(&mut logs);
        if self.output.events.is_empty() {
            self.output = output;
        } else {
            let offset = self.output.events.len();
            self.output.events.append(&mut output.events);
            self.output.positions.extend(
                output
                    .positions
                    .into_iter()
                    .map(|(i, position)| (offset + i, position)),
            );
            self.output.positions_3d.extend(
                output
                    .positions_3d
                    .into_iter()
                    .map(|(i, position)| (offset + i, position)),
            );
        }
    }

    /// Marks a named section of `tick` for the runner's profiler. Without an attached recorder
    /// (headless sessions, replays, tests), this costs a single pointer check and records nothing.
    pub fn scope<R>(&mut self, name: &'static str, f: impl FnOnce(&mut Self) -> R) -> R {
        run_scope(self, |ctx| &mut ctx.profiler, name, f)
    }

    pub(crate) fn with_profiler<R>(
        &mut self,
        recorder: &mut ScopeRecorder,
        f: impl FnOnce(&mut Self) -> R,
    ) -> R {
        run_attached(self, |ctx| &mut ctx.profiler, recorder, f)
    }

    pub fn tick(&self) -> u32 {
        self.tick
    }

    /// The seed this tick's random numbers come from: the session's seed, the one `init` received. Inside a `Shell`
    /// it is the current run's seed, the one the inner game's `init` received. It is part of every replay, so reading
    /// it keeps the game deterministic; use it for generation inside a tick (a new floor, a reroll) with
    /// `fixed::rand` or `Rng::new`.
    pub fn seed(&self) -> u32 {
        self.seed
    }

    /// Publishes a decision detail for replay queries: `kind` such as `"wanderer.step"`, `id` (which one) and a
    /// closure building its JSON, run only while a query asks about it. Otherwise this is one `Option` check. The
    /// closure must only read: a probe that changes state gives wrong answers (or fails the query when the change
    /// reaches the hash or the events).
    pub fn probe(
        &mut self,
        kind: &'static str,
        id: u32,
        value: impl FnOnce() -> serde_json::Value,
    ) {
        if let Some(log) = &mut self.probes {
            log.offer(kind, id, value);
        }
    }

    /// Runs `f` with `log` attached, then hands it back with what the probes left in it.
    pub(crate) fn with_probes<R>(
        &mut self,
        log: &mut ProbeLog,
        f: impl FnOnce(&mut Self) -> R,
    ) -> R {
        self.probes = Some(core::mem::take(log));
        let r = f(self);
        *log = self.probes.take().unwrap_or_default();
        r
    }

    /// A random `u32` that depends only on the seed, this tick, `id` and `stream`.
    pub fn rand(&self, stream: u32, id: u32) -> u32 {
        fixed::rand(self.seed, self.tick, id, stream)
    }

    /// This tick's random numbers as a value that outlives the borrow, for code (such as a mod host) that cannot
    /// hold the context: `randomness().rand(stream, id) == rand(stream, id)`.
    pub fn randomness(&self) -> Randomness {
        Randomness {
            seed: self.seed,
            tick: self.tick,
        }
    }

    pub fn emit(&mut self, kind: &'static str, id: u32, value: i32) {
        let leaves = || kind.starts_with(crate::signal::ASK) || crate::progress::is_report(kind);
        if !self.drops_asks || !leaves() {
            self.output.events.push(Event { kind, id, value });
        }
    }

    /// Records `cmd` as this tick's reserved `video.*` event through `emit`, so it lands in `Session::events`,
    /// the replay and the event log exactly like any other event.
    pub fn video(&mut self, cmd: crate::video::VideoCmd) {
        self.emit(cmd.kind(), cmd.id(), cmd.value());
    }

    /// Emits an event with a world position for presentation, such as positional audio.
    pub fn emit_at(&mut self, kind: &'static str, id: u32, value: i32, position: WorldPos) {
        let index = self.output.events.len();
        self.emit(kind, id, value);
        if self.output.events.len() > index {
            self.output
                .positions
                .insert(index, EventPosition(position.rebase()));
        }
    }

    /// Emits an event with a 3D world position for presentation, such as 3D positional audio.
    pub fn emit_at_3d(&mut self, kind: &'static str, id: u32, value: i32, position: WorldPos3) {
        let index = self.output.events.len();
        self.emit(kind, id, value);
        if self.output.events.len() > index {
            self.output
                .positions_3d
                .insert(index, EventPosition3d(position.rebase()));
        }
    }

    pub fn events(&self) -> &[Event] {
        &self.output.events
    }

    pub fn event_positions(&self) -> &EventPositions {
        &self.output.positions
    }

    pub fn event_positions_3d(&self) -> &EventPositions3d {
        &self.output.positions_3d
    }

    /// The tick's events and its mod log lines.
    pub(crate) fn into_parts(self) -> (TickEvents, Vec<(usize, String)>) {
        (self.output, self.mod_logs)
    }
}

/// Folds a game's fields, in order, into two 32-bit lanes. Unlike `StateHash::combine`, swapping
/// two writes changes the result.
pub struct StateHasher {
    a: u32,
    b: u32,
}

impl Default for StateHasher {
    fn default() -> Self {
        StateHasher::new()
    }
}

impl StateHasher {
    pub fn new() -> StateHasher {
        StateHasher {
            a: mix32(0x9E37_79B9),
            b: mix32(0x85EB_CA6B),
        }
    }

    pub fn write_u32(&mut self, v: u32) {
        self.a = mix32(self.a ^ v);
        self.b = mix32(self.b.wrapping_add(v) ^ 0xC2B2_AE35);
    }

    pub fn write_i32(&mut self, v: i32) {
        self.write_u32(v as u32);
    }

    pub fn write_fx(&mut self, v: Fx) {
        self.write_i32(v.0);
    }

    /// The chunk, then the local offset, per axis.
    pub fn write_pos(&mut self, p: WorldPos) {
        for c in p.chunk {
            self.write_i32(c);
        }
        for l in p.local {
            self.write_fx(l);
        }
    }

    pub fn finish(self) -> StateHash {
        StateHash {
            a: self.a,
            b: self.b,
        }
    }
}

#[test]
fn reused_events_start_empty_and_shed_bursts() {
    let mut first = TickCtx::new(1, 0);
    first.emit_at("first", 1, 2, fixed::WorldPos::default());
    let (mut previous, _) = first.into_parts();
    let storage = previous.events.as_ptr();
    let mut second = TickCtx::new(1, 1);
    second.reuse_events(&mut previous);
    assert!(second.events().is_empty());
    assert!(second.event_positions().is_empty());
    second.emit("next", 2, 3);
    assert_eq!(second.events().as_ptr(), storage);
    assert_eq!(second.events()[0].kind, "next");
    let (mut burst, _) = second.into_parts();
    burst.events.reserve(100);
    let mut third = TickCtx::new(1, 2);
    third.reuse_events(&mut burst);
    assert_eq!(third.output.events.capacity(), 0);
}
