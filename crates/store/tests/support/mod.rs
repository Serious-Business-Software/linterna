//! A store the test speaks for, and a game's `Purchases` with a `StoreService` for a host.
#![allow(dead_code)]

use game::purchases::{Outcome, Period, Product, Purchases};
use game::save::{MemoryStore, SaveStore, SharedStore};
use game::{Inputs, Signal, TickCtx};
use services::Service;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use store::{
    Ledger, Listing, StoreAnswer, StoreBackend, StoreRequest, StoreService, TransactionId,
};

pub static PRODUCTS: [Product; 4] = [
    Product::unlock("full", "Full game", ""),
    Product::consumable("gems", "Gems", ""),
    Product::subscription("club", "club", Period::Month, "Club", ""),
    Product::unlock("old", "Old", "").retired(),
];
pub const FULL: u32 = 0;
pub const GEMS: u32 = 1;
pub const CLUB: u32 = 2;
pub const OLD: u32 = 3;
pub const MINUTE: u64 = 60_000;
pub const NOW: u64 = 1_800_000_000_000;

/// A store the test speaks for: it notes what it is asked, and says only what the test tells it to.
#[derive(Clone, Default)]
pub struct Puppet {
    pub asked: Arc<Mutex<Vec<String>>>,
    pub answers: Arc<Mutex<VecDeque<StoreAnswer>>>,
}

impl Puppet {
    pub fn say(&self, answer: StoreAnswer) {
        self.answers.lock().unwrap().push_back(answer);
    }

    /// What it was asked since the last call, such as `buy full`.
    pub fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.asked.lock().unwrap())
    }

    pub fn sells_and_lists(&self, owned: &[&str]) {
        let listing = |p: &Product| Listing {
            product: p.id.into(),
            title: p.title.to_uppercase(),
            price: "4,99 €".into(),
        };
        self.say(StoreAnswer::Products(
            PRODUCTS[..3].iter().map(listing).collect(),
        ));
        self.say(StoreAnswer::Owned(
            owned.iter().map(|p| (*p).into()).collect(),
        ));
    }
}

impl StoreBackend for Puppet {
    fn id(&self) -> String {
        "puppet".into()
    }

    fn begin(&mut self, request: StoreRequest) {
        self.asked.lock().unwrap().push(match request {
            StoreRequest::Products(all) => format!("products {}", all.len()),
            StoreRequest::Refresh => "refresh".into(),
            StoreRequest::Buy { product } => format!("buy {product}"),
            StoreRequest::Restore => "restore".into(),
            StoreRequest::Manage => "manage".into(),
            StoreRequest::Finish(id) => format!("finish {}", id.0),
        });
    }

    fn poll(&mut self) -> Option<StoreAnswer> {
        self.answers.lock().unwrap().pop_front()
    }
}

/// Slots that can be made to fail.
#[derive(Clone)]
pub struct Slots {
    pub kept: SharedStore<MemoryStore>,
    pub full: Arc<Mutex<bool>>,
}

impl SaveStore for Slots {
    fn read(&self, slot: &str) -> Result<Option<String>, String> {
        self.kept.read(slot)
    }
    fn write(&mut self, slot: &str, text: &str) -> Result<(), String> {
        if *self.full.lock().unwrap() {
            return Err("the disk is full".into());
        }
        self.kept.write(slot, text)
    }
    fn remove(&mut self, slot: &str) -> Result<bool, String> {
        self.kept.remove(slot)
    }
    fn slots(&self) -> Result<Vec<String>, String> {
        self.kept.slots()
    }
}

/// A game's `Purchases` with a `StoreService` for a host.
pub struct Desk {
    pub store: Puppet,
    pub slots: Slots,
    pub service: StoreService,
    pub game: Purchases,
    pub now: u64,
    pub results: Vec<(Option<u32>, Outcome)>,
}

pub fn desk(store: Puppet, slots: Slots, now: u64) -> Desk {
    Desk {
        service: StoreService::new("game", &PRODUCTS, store.clone(), slots.clone()),
        store,
        slots,
        game: Purchases::default(),
        now,
        results: Vec::new(),
    }
}

pub fn new_desk() -> Desk {
    let slots = Slots {
        kept: SharedStore::new(MemoryStore::default()),
        full: Arc::default(),
    };
    desk(Puppet::default(), slots, NOW)
}

/// An open shop in which `owned` is owned, with the opening requests out of the way.
pub fn open_desk(owned: &[&str]) -> Desk {
    let mut desk = new_desk();
    desk.store.sells_and_lists(owned);
    desk.run();
    desk.store.asked();
    desk
}

impl Desk {
    /// Ticks until the service has nothing more to say, and returns the signals.
    pub fn run(&mut self) -> Vec<Signal> {
        let mut said = Vec::new();
        while let Some(signal) = self.service.poll(self.now) {
            self.game.update(&Inputs {
                signal: Some(signal),
                ..Inputs::default()
            });
            let result = self.game.result();
            self.results.extend(result.map(|r| (r.product, r.outcome)));
            said.push(signal);
        }
        said
    }

    pub fn wait(&mut self, ms: u64) -> Vec<Signal> {
        self.now += ms;
        self.run()
    }

    /// One tick of the game, whose requests reach the service.
    pub fn play(&mut self, tick: impl FnOnce(&mut Purchases, &mut TickCtx)) {
        let mut ctx = TickCtx::new(0, 0);
        tick(&mut self.game, &mut ctx);
        for event in ctx.events() {
            self.service.handle(event, self.now);
        }
        self.run();
    }

    pub fn bought(&mut self, product: &str, transaction: &str, quantity: u32) {
        self.store.say(StoreAnswer::Bought {
            product: product.into(),
            transaction: TransactionId(transaction.into()),
            quantity,
        });
        self.run();
    }

    pub fn ended(&mut self, product: Option<&str>, outcome: Outcome) {
        self.store.say(StoreAnswer::Ended {
            product: product.map(Into::into),
            outcome,
        });
        self.run();
    }

    pub fn results(&mut self) -> Vec<(Option<u32>, Outcome)> {
        std::mem::take(&mut self.results)
    }

    /// The app is closed and started again on the same device.
    pub fn restart(self) -> Desk {
        desk(Puppet::default(), self.slots, self.now)
    }

    pub fn ledger(&self) -> Ledger {
        Ledger::load(&mut self.slots.clone(), "game").0
    }
}
