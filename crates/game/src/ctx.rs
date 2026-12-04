//! The per-tick context and the ordered state hasher.

use crate::{EventPosition, EventPositions};
use fixed::{Fx, StateHash, WorldPos, mix32};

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
}

/// What a game may use besides its own state during a tick: the tick number, stateless random
/// numbers and an event log.
pub struct TickCtx {
    seed: u32,
    tick: u32,
    output: TickEvents,
}

impl TickCtx {
    pub fn new(seed: u32, tick: u32) -> TickCtx {
        TickCtx {
            seed,
            tick,
            output: TickEvents::default(),
        }
    }

    pub(crate) fn at_seed_tick(&mut self, seed: u32, tick: u32, run: impl FnOnce(&mut Self)) {
        let mut inner = Self::new(seed, tick);
        run(&mut inner);
        if self.output.events.is_empty() {
            self.output = inner.output;
        } else {
            let offset = self.output.events.len();
            self.output.events.append(&mut inner.output.events);
            self.output.positions.extend(
                inner
                    .output
                    .positions
                    .into_iter()
                    .map(|(i, position)| (offset + i, position)),
            );
        }
    }

    pub fn tick(&self) -> u32 {
        self.tick
    }

    /// A random `u32` that depends only on the seed, this tick, `id` and `stream`.
    pub fn rand(&self, stream: u32, id: u32) -> u32 {
        fixed::rand(self.seed, self.tick, id, stream)
    }

    pub fn emit(&mut self, kind: &'static str, id: u32, value: i32) {
        self.output.events.push(Event { kind, id, value });
    }

    /// Emits an event with a world position for presentation, such as positional audio.
    pub fn emit_at(&mut self, kind: &'static str, id: u32, value: i32, position: WorldPos) {
        let index = self.output.events.len();
        self.emit(kind, id, value);
        self.output
            .positions
            .insert(index, EventPosition(position.rebase()));
    }

    pub fn events(&self) -> &[Event] {
        &self.output.events
    }

    pub fn event_positions(&self) -> &EventPositions {
        &self.output.positions
    }

    pub(crate) fn into_output(self) -> TickEvents {
        self.output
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
