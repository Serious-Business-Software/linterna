use crate::{Ledger, Listing, StoreBackend, StoreRequest};
use game::purchases::{self, Product, ProductKind};
use game::save::SaveStore;
use game::{Event, Signal, SignalKind};
use services::Service;
use std::collections::BTreeMap;

mod answers;

/// How long a store may take to answer at the start before the ledger's last answer is used.
const START_MS: u64 = 10_000;

/// The service named `store`: it answers a game's `Purchases` from a [`StoreBackend`] and the [`Ledger`].
pub struct StoreService {
    game: String,
    products: &'static [Product],
    backend: Box<dyn StoreBackend>,
    slots: Box<dyn SaveStore + Send>,
    ledger: Ledger,
    listings: BTreeMap<u32, Listing>,
    reach: Reach,
    /// Whether the store has listed the products and what is owned since it was last out of reach.
    heard: [bool; 2],
    /// State as the game last heard it, so only a change is said.
    said: BTreeMap<(SignalKind, u32), i64>,
    /// When to compare what the game has heard with how things are: at once after any news, else once a second.
    look_at_ms: u64,
    problems: Vec<String>,
}

/// Whether the store can be reached.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reach {
    /// Nothing was asked yet.
    New,
    /// Asked at this time, and still waiting.
    Asked(u64),
    Ready,
    Unavailable,
}

impl StoreService {
    /// The store service of `game`, which sells `products` through `backend` and keeps its ledger in `slots`.
    pub fn new(
        game: &str,
        products: &'static [Product],
        backend: impl StoreBackend + 'static,
        mut slots: impl SaveStore + Send + 'static,
    ) -> StoreService {
        let (ledger, problem) = Ledger::load(&mut slots, game);
        StoreService {
            game: game.into(),
            products,
            backend: Box::new(backend),
            slots: Box::new(slots),
            ledger,
            listings: BTreeMap::new(),
            reach: Reach::New,
            heard: [false; 2],
            said: BTreeMap::new(),
            look_at_ms: 0,
            problems: problem.into_iter().collect(),
        }
    }

    fn index(&self, product: &str) -> Option<u32> {
        let at = self.products.iter().position(|p| p.id == product)?;
        u32::try_from(at).ok()
    }

    /// The state the game should have heard, the status last.
    fn state(&self, now_ms: u64) -> Vec<Signal> {
        let mut words = vec![0i64; self.products.len().div_ceil(32)];
        let mut state = Vec::new();
        for (i, product) in self.products.iter().enumerate() {
            if self.ledger.owns(product, now_ms) {
                words[i / 32] |= 1 << (i % 32);
            }
            if product.kind == ProductKind::Consumable {
                let left = i64::from(self.ledger.balance(product.id));
                state.push((purchases::BALANCE, i as u32, left));
            }
        }
        let words = (0..)
            .zip(words)
            .map(|(i, word)| (purchases::OWNED, i, word));
        let status = match self.reach {
            Reach::New | Reach::Asked(_) => 0,
            Reach::Ready => 1,
            Reach::Unavailable => 2,
        };
        let last = [(purchases::BUSY, 0, 0), (purchases::STATUS, 0, status)];
        let all = words.chain(state).chain(last);
        all.map(|(kind, id, value)| Signal { kind, id, value })
            .collect()
    }

    /// Notes a signal as said and returns it, or `None` if the game has already heard exactly that.
    fn news(&mut self, signal: Signal) -> Option<Signal> {
        let old = self.said.insert((signal.kind, signal.id), signal.value);
        (old != Some(signal.value)).then_some(signal)
    }

    fn reach_out(&mut self) {
        self.heard = [false; 2];
        self.backend.begin(StoreRequest::Products(self.products));
        self.backend.begin(StoreRequest::Refresh);
    }

    fn save(&mut self) {
        if let Err(why) = self.ledger.save(&mut *self.slots, &self.game) {
            self.problems
                .push(format!("the ledger is not saved: {why}"));
        }
    }

    /// Everything that happens because time passed.
    fn clock(&mut self, now_ms: u64) {
        if self.reach == Reach::New {
            self.reach = Reach::Asked(now_ms);
            self.reach_out();
        }
        if matches!(self.reach, Reach::Asked(since) if now_ms - since >= START_MS) {
            self.reach = Reach::Unavailable;
        }
    }
}

impl Service for StoreService {
    fn name(&self) -> &'static str {
        "store"
    }

    fn handle(&mut self, _: &Event, _: u64) {}

    fn poll(&mut self, now_ms: u64) -> Option<Signal> {
        if self.reach == Reach::New {
            self.clock(now_ms);
            let status = purchases::STATUS;
            return self.news(Signal {
                kind: status,
                id: 0,
                value: 0,
            });
        }
        while let Some(answer) = self.backend.poll() {
            if self.hear(answer, now_ms) {
                break;
            }
        }
        self.clock(now_ms);
        if now_ms >= self.look_at_ms {
            let state = self.state(now_ms);
            if let Some(news) = state.into_iter().find_map(|signal| self.news(signal)) {
                return Some(news);
            }
            self.look_at_ms = now_ms + 1_000;
        }
        None
    }

    fn resumed(&mut self, _: u64) {
        if self.reach == Reach::Ready {
            self.backend.begin(StoreRequest::Refresh);
        }
    }

    fn problems(&mut self) -> Vec<String> {
        std::mem::take(&mut self.problems)
    }

    fn text(&self, key: &str, id: u32) -> Option<String> {
        let listing = self.listings.get(&id)?;
        match key {
            "store.price" => Some(listing.price.clone()),
            "store.title" => Some(listing.title.clone()),
            _ => None,
        }
    }
}
