#![forbid(unsafe_code)]
//! Purchases for Linterna games (HS). A game lists what it sells in `Game::products` and asks through
//! `game::purchases::Purchases`. This crate is the host's side: [`StoreService`] answers the game, keeps the
//! [`Ledger`] and runs one purchase at a time, and a [`StoreBackend`] talks to one store.

pub mod bridge;
pub mod conformance;
mod ledger;
mod service;
#[cfg(any(debug_assertions, feature = "test-store"))]
mod test_store;

pub mod ui;

pub use ledger::Ledger;
pub use service::StoreService;
#[cfg(any(debug_assertions, feature = "test-store"))]
pub use test_store::TestStore;

use game::purchases::{Outcome, Product};
use serde::{Deserialize, Serialize};
use services::Sheet;

/// Where purchases happen: the App Store, Google Play, a server or a pretend store. Neither [`StoreBackend::begin`]
/// nor [`StoreBackend::poll`] may block; an answer comes from `poll` whenever it is ready, asked for or not.
pub trait StoreBackend: Send {
    /// Names the store, such as `app-store`; never a secret.
    fn id(&self) -> String;
    fn begin(&mut self, request: StoreRequest);
    fn poll(&mut self) -> Option<StoreAnswer>;

    /// A question for the engine to draw over the game, for a store with no screen of its own.
    fn sheet(&self) -> Option<Sheet> {
        None
    }

    /// The player pressed the button at `choice` in [`StoreBackend::sheet`].
    fn choose(&mut self, choice: usize) {
        let _ = choice;
    }
}

/// What the engine asks of a store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreRequest {
    /// Look up what the game sells. Answered with [`StoreAnswer::Products`].
    Products(&'static [Product]),
    /// List what is owned now, without ever asking the player to sign in. Answered with [`StoreAnswer::Owned`].
    Refresh,
    /// Open the store's sheet. Answered with [`StoreAnswer::Bought`] or [`StoreAnswer::Ended`].
    Buy { product: String },
    /// Bring back earlier purchases; the store may ask the player to sign in. Answered with
    /// [`StoreAnswer::Owned`] and then [`StoreAnswer::Ended`] without a product.
    Restore,
    /// Open the store's own screen for changing or cancelling a subscription.
    Manage,
    /// The purchase was recorded, so the store may stop delivering it. Asked again until answered with
    /// [`StoreAnswer::Finished`].
    Finish(TransactionId),
}

/// What a store says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreAnswer {
    /// The products the store knows, as it writes them. One that is missing cannot be bought.
    Products(Vec<Listing>),
    /// Every unlock owned and every subscription active now, replacing the last list.
    Owned(Vec<String>),
    /// Paid and checked. It comes again, in later sessions too, until the store has heard that it is finished.
    Bought {
        product: String,
        transaction: TransactionId,
        quantity: u32,
    },
    /// The store will not deliver this purchase again.
    Finished(TransactionId),
    /// A purchase, or a restore when there is no product, ended without a [`StoreAnswer::Bought`].
    Ended {
        product: Option<String>,
        outcome: Outcome,
    },
    /// The money went back.
    Refunded(TransactionId),
    /// The store cannot be used now, and why, for the developer's log.
    Unavailable(String),
}

/// A store's own name for one purchase: a transaction id or a purchase token. It never leaves the host.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TransactionId(pub String);

/// A product as the store shows it to this player: in their language and currency.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listing {
    pub product: String,
    pub title: String,
    pub price: String,
}

impl StoreBackend for Box<dyn StoreBackend> {
    fn id(&self) -> String {
        (**self).id()
    }

    fn begin(&mut self, request: StoreRequest) {
        (**self).begin(request);
    }

    fn poll(&mut self) -> Option<StoreAnswer> {
        (**self).poll()
    }

    fn sheet(&self) -> Option<Sheet> {
        (**self).sheet()
    }

    fn choose(&mut self, choice: usize) {
        (**self).choose(choice);
    }
}

/// The pretend store for `game`, keeping its player in `slots` when there are some; in a build that must not have it
/// (see [`TestStore`]), a store that is unavailable.
pub fn pretend(
    slots: Option<impl game::save::SaveStore + Send + 'static>,
    game: &str,
) -> Box<dyn StoreBackend> {
    #[cfg(any(debug_assertions, feature = "test-store"))]
    return Box::new(slots.map_or_else(TestStore::new, |slots| TestStore::kept_in(slots, game)));
    #[cfg(not(any(debug_assertions, feature = "test-store")))]
    {
        let _ = (slots, game);
        Box::new(NoStore)
    }
}

/// The store of a build that has none: everything is unavailable.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoStore;

impl StoreBackend for NoStore {
    fn id(&self) -> String {
        "none".into()
    }

    fn begin(&mut self, _: StoreRequest) {}

    fn poll(&mut self) -> Option<StoreAnswer> {
        Some(StoreAnswer::Unavailable("this build has no store".into()))
    }
}
