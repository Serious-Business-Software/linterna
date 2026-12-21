#![forbid(unsafe_code)]
//! Purchases for Linterna games (HS). A game lists what it sells in `Game::products` and asks through
//! `game::purchases::Purchases`; this crate is the host's side.

mod ledger;

pub use ledger::Ledger;

use serde::{Deserialize, Serialize};

/// A store's own name for one purchase: a transaction id or a purchase token. It never leaves the host.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TransactionId(pub String);
