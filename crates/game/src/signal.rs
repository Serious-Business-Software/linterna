//! The answer half of an event (HS). A tick asks a host service for something with [`TickCtx::ask`], which emits an
//! event; the answer comes back as a [`Signal`] in a later tick's [`Inputs`](crate::Inputs). Like every input it is
//! recorded, so a replay hears what the live session heard and asks nobody for anything.
//!
//! Signals hold numbers only. A price, a name, a code or anything else that is text or belongs to a person never
//! enters one, because inputs end up in saves, replays and bug reports.

mod book;

use crate::prelude::*;
pub use book::SignalBook;

use crate::{StateHasher, TickCtx};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What every request's event kind starts with, so hosts can tell a request from other events.
pub const ASK: &str = "ask.";

/// What a signal is about: a stable name such as `store.owned`, hashed at compile time. It is part of the replay
/// format, so a name must never change its meaning once shipped. A kind a game does not know is ignored.
///
/// The number also says how the kind behaves, so whoever passes signals on needs no list of names: news that is
/// heard once ([`SignalKind::once`]), or something that stays true until it is said again ([`SignalKind::state`]
/// and [`SignalKind::status`]).
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct SignalKind(pub u32);

const CLASS: u32 = 0b11 << 30;
const STATE: u32 = 0b01 << 30;
const STATUS: u32 = 0b10 << 30;

impl SignalKind {
    /// News, such as the result of a purchase: heard on one tick and never said again.
    pub const fn once(name: &str) -> SignalKind {
        SignalKind(Self::hash(name) & !CLASS)
    }

    /// Something that stays true until it is said again, such as what is owned: one value for each `id`.
    pub const fn state(name: &str) -> SignalKind {
        SignalKind(Self::hash(name) & !CLASS | STATE)
    }

    /// Whether a service has said everything it knows. A state whose value 0 always means "starting": a service
    /// says it first, then its other state, then what it has become.
    pub const fn status(name: &str) -> SignalKind {
        SignalKind(Self::hash(name) & !CLASS | STATUS)
    }

    /// Whether this kind keeps its last value: a [`state`](SignalKind::state) or a [`status`](SignalKind::status).
    pub const fn is_state(self) -> bool {
        self.0 & CLASS != 0
    }

    /// Whether this kind was made by [`SignalKind::status`].
    pub const fn is_status(self) -> bool {
        self.0 & CLASS == STATUS
    }

    /// FNV-1a.
    const fn hash(name: &str) -> u32 {
        let mut h: u32 = 0x811C_9DC5;
        let bytes = name.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            h = (h ^ bytes[i] as u32).wrapping_mul(0x0100_0193);
            i += 1;
        }
        h
    }
}

/// A host's answer to a game. It mirrors [`Event`](crate::Event), which goes the other way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Signal {
    pub kind: SignalKind,
    pub id: u32,
    pub value: i64,
}

impl Signal {
    pub(crate) fn hash_into(self, h: &mut StateHasher) {
        h.write_u32(self.kind.0);
        h.write_u32(self.id);
        h.write_u32(self.value as u32);
        h.write_u32((self.value >> 32) as u32);
    }
}

impl TickCtx {
    /// Asks a host service for something: emits an event whose kind starts with [`ASK`], such as `ask.store.buy`.
    /// Replays, headless runs and online matches have no services, so nobody acts on it there.
    ///
    /// # Panics
    /// When `kind` does not start with [`ASK`].
    pub fn ask(&mut self, kind: &'static str, id: u32, value: i32) {
        assert!(
            kind.starts_with(ASK),
            "a request's kind must start with {ASK:?}, but this one is {kind:?}"
        );
        self.emit(kind, id, value);
    }
}

/// What host services know that only the screen may show, by key and id: text such as a price. It is never state.
pub trait ServiceText {
    fn text(&self, key: &str, id: u32) -> Option<String>;
}
