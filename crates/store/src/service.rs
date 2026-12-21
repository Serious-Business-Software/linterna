use crate::{Ledger, Listing, StoreBackend, StoreRequest, TransactionId};
use game::purchases::{self, Outcome, Product, ProductKind};
use game::save::SaveStore;
use game::{Event, Signal, SignalKind};
use services::{Service, Sheet};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

mod answers;
mod retry;

use retry::Retry;

/// How long a player may take over a purchase before the shop is freed. A purchase that is paid later still counts.
const PATIENCE_MS: u64 = 10 * 60_000;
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
    /// The purchase (or the restore, `None`) under way and when it began.
    current: Option<(Option<u32>, u64)>,
    /// State as the game last heard it, so only a change is said.
    said: BTreeMap<(SignalKind, u32), i64>,
    results: VecDeque<Signal>,
    /// When to compare what the game has heard with how things are: at once after any news, else once a second.
    look_at_ms: u64,
    /// The ledger has changes that could not be written yet.
    unsaved: bool,
    /// The written ledger could not be read, so it must not be replaced.
    unread: bool,
    saving: Retry,
    finishing: Retry,
    reaching: Retry,
    problems: Vec<String>,
    /// Products this version does not sell that were already reported.
    strangers: BTreeSet<String>,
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
        slots: impl SaveStore + Send + 'static,
    ) -> StoreService {
        let mut service = StoreService {
            game: game.into(),
            products,
            backend: Box::new(backend),
            slots: Box::new(slots),
            ledger: Ledger::default(),
            listings: BTreeMap::new(),
            reach: Reach::New,
            heard: [false; 2],
            current: None,
            said: BTreeMap::new(),
            results: VecDeque::new(),
            look_at_ms: 0,
            unsaved: false,
            unread: false,
            saving: Retry::after(1_000),
            finishing: Retry::after(5_000),
            reaching: Retry::after(30_000),
            problems: Vec::new(),
            strangers: BTreeSet::new(),
        };
        service.catch_up();
        service
    }

    fn index(&self, product: &str) -> Option<u32> {
        let at = self.products.iter().position(|p| p.id == product)?;
        u32::try_from(at).ok()
    }

    fn product(&self, index: u32) -> Option<&'static Product> {
        self.products.get(index as usize)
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
        let busy = match self.current {
            None => 0,
            Some((None, _)) => -1,
            Some((Some(product), _)) => i64::from(product) + 1,
        };
        let status = match self.reach {
            Reach::New | Reach::Asked(_) => 0,
            Reach::Ready => 1,
            Reach::Unavailable => 2,
        };
        let last = [(purchases::BUSY, 0, busy), (purchases::STATUS, 0, status)];
        let all = words.chain(state).chain(last);
        all.map(|(kind, id, value)| Signal { kind, id, value })
            .collect()
    }

    /// Notes a signal as said and returns it, or `None` if the game has already heard exactly that.
    fn news(&mut self, signal: Signal) -> Option<Signal> {
        let old = self.said.insert((signal.kind, signal.id), signal.value);
        (old != Some(signal.value)).then_some(signal)
    }

    /// Starts a purchase or a restore, or answers at once why not.
    fn start(&mut self, product: Option<u32>, now_ms: u64) {
        // The game believes it is busy from here on, so it must hear how it stands even if nothing changed.
        self.said.remove(&(purchases::BUSY, 0));
        let sold = product.map(|index| self.product(index).filter(|p| !p.retired));
        let request = match sold {
            _ if self.reach != Reach::Ready => return self.tell(product, Outcome::Unavailable),
            _ if self.current.is_some() => return self.tell(product, Outcome::Failed),
            Some(None) => return self.tell(product, Outcome::Failed),
            // Without a listing there is no price to agree to.
            Some(_) if !product.is_some_and(|p| self.listings.contains_key(&p)) => {
                return self.tell(product, Outcome::Failed);
            }
            Some(Some(p)) if self.ledger.owns(p, now_ms) => {
                return self.tell(product, Outcome::Purchased);
            }
            Some(Some(p)) => StoreRequest::Buy {
                product: p.id.into(),
            },
            None => StoreRequest::Restore,
        };
        self.current = Some((product, now_ms));
        self.backend.begin(request);
    }

    /// Queues the result of a purchase, or of a restore when `product` is `None`.
    fn tell(&mut self, product: Option<u32>, outcome: Outcome) {
        self.look_at_ms = 0;
        self.results.push_back(Signal {
            kind: purchases::RESULT,
            id: product.map_or(0, |p| p.saturating_add(1)),
            value: outcome.code(),
        });
    }

    fn reach_out(&mut self) {
        self.heard = [false; 2];
        self.backend.begin(StoreRequest::Products(self.products));
        self.backend.begin(StoreRequest::Refresh);
    }

    /// Takes in what was written to the ledger since, by the same game in another window or tab. Every change starts
    /// here, so that neither undoes what the other did.
    fn catch_up(&mut self) {
        match Ledger::read(&mut *self.slots, &self.game) {
            Ok((written, problem)) => {
                self.problems.extend(problem);
                self.ledger.merge(written);
                self.unread = false;
            }
            Err(why) => {
                if !std::mem::replace(&mut self.unread, true) {
                    self.problems.push(format!("the ledger: {why}"));
                }
                self.unsaved = true;
            }
        }
    }

    /// Writes the ledger. Until that has worked no purchase is finished, so a crash cannot lose one.
    fn save(&mut self) {
        if self.unread {
            return;
        }
        match self.ledger.save(&mut *self.slots, &self.game) {
            Ok(()) => self.unsaved = false,
            Err(why) => {
                if !std::mem::replace(&mut self.unsaved, true) {
                    self.problems
                        .push(format!("the ledger is not saved: {why}"));
                }
            }
        }
    }

    /// Tells the store about every recorded purchase it has not confirmed as finished.
    fn finish_all(&mut self) {
        let open: Vec<TransactionId> = self.ledger.unfinished().cloned().collect();
        for transaction in open.into_iter().filter(|_| !self.unsaved) {
            self.backend.begin(StoreRequest::Finish(transaction));
        }
    }

    /// Everything that happens because time passed.
    fn clock(&mut self, now_ms: u64) {
        if self.reach == Reach::New {
            self.reach = Reach::Asked(now_ms);
            self.reach_out();
            self.finish_all();
            self.finishing.restart(now_ms);
            self.reaching.restart(now_ms);
        }
        if self.unsaved && self.saving.due(now_ms) {
            self.look_at_ms = 0;
            self.catch_up();
            self.save();
            if !self.unsaved {
                self.finish_all();
                self.finishing.restart(now_ms);
            }
        }
        if self.ledger.unfinished().next().is_some() && self.finishing.due(now_ms) {
            self.finish_all();
        }
        if matches!(self.reach, Reach::Asked(since) if now_ms - since >= START_MS) {
            self.reach = Reach::Unavailable;
            self.reaching.restart(now_ms);
        }
        if self.reach == Reach::Unavailable && self.reaching.due(now_ms) {
            self.reach_out();
        }
        if let Some((product, since)) = self.current
            && now_ms - since >= PATIENCE_MS
        {
            self.current = None;
            self.tell(product, Outcome::Failed);
        }
    }
}

impl Service for StoreService {
    fn name(&self) -> &'static str {
        "store"
    }

    fn handle(&mut self, event: &Event, now_ms: u64) {
        self.look_at_ms = 0;
        match event.kind {
            purchases::BUY => self.start(Some(event.id), now_ms),
            purchases::RESTORE => self.start(None, now_ms),
            purchases::MANAGE => self.backend.begin(StoreRequest::Manage),
            purchases::SPEND => {
                let units = u32::try_from(event.value).unwrap_or(0);
                if let Some(product) = self.product(event.id).filter(|_| units > 0) {
                    self.catch_up();
                    self.ledger.spend(product.id, units);
                    self.said.remove(&(purchases::BALANCE, event.id));
                    self.save();
                }
            }
            _ => {}
        }
    }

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
        self.listen(now_ms);
        self.clock(now_ms);
        self.listen(now_ms);
        if now_ms >= self.look_at_ms {
            let state = self.state(now_ms);
            if let Some(news) = state.into_iter().find_map(|signal| self.news(signal)) {
                return Some(news);
            }
            self.look_at_ms = now_ms + 1_000;
        }
        self.results.pop_front()
    }

    fn resumed(&mut self, now_ms: u64) {
        match self.reach {
            Reach::Ready => self.backend.begin(StoreRequest::Refresh),
            Reach::Unavailable => {
                self.reach_out();
                self.reaching.restart(now_ms);
            }
            Reach::New | Reach::Asked(_) => {}
        }
    }

    fn sheet(&self) -> Option<Sheet> {
        self.backend.sheet()
    }

    fn choose(&mut self, choice: usize) {
        self.backend.choose(choice);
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
