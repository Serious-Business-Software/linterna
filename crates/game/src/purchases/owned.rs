use crate::{Inputs, SignalKind, StateHasher, TickCtx};
use alloc::collections::BTreeMap;
use serde::{Deserialize, Serialize};

/// The request [`Purchases::buy`] makes: `id` is the product.
pub const BUY: &str = "ask.store.buy";
/// The request [`Purchases::restore`] makes.
pub const RESTORE: &str = "ask.store.restore";
/// The request [`Purchases::manage`] makes.
pub const MANAGE: &str = "ask.store.manage";
/// The request [`Purchases::spend`] makes: `id` is the product, `value` how many.
pub const SPEND: &str = "ask.store.spend";

/// The key of a product's price as the store writes it; `id` is the product.
pub const PRICE: &str = "store.price";
/// The key of a product's title in the player's language; `id` is the product.
pub const TITLE: &str = "store.title";

/// 0 starting, 1 ready, 2 unavailable.
pub const STATUS: SignalKind = SignalKind::status("store.status");
/// `id` is a word index and the value 32 ownership bits: product `32 * id + bit`.
pub const OWNED: SignalKind = SignalKind::state("store.owned");
/// `id` is a consumable and the value how many are left to spend.
pub const BALANCE: SignalKind = SignalKind::state("store.balance");
/// 0 idle, -1 restoring, otherwise the product being bought plus 1.
pub const BUSY: SignalKind = SignalKind::state("store.busy");
/// `id` is the product plus 1, or 0 for a restore; the value is [`Outcome::code`].
pub const RESULT: SignalKind = SignalKind::once("store.result");

/// How a purchase or a restore ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    /// Paid. What was bought is already owned, or in the balance.
    Purchased,
    /// A restore finished and something is owned.
    Restored,
    /// A restore finished and there was nothing to bring back.
    NothingToRestore,
    /// The player closed the store's sheet. Nothing needs saying.
    Cancelled,
    /// Waiting for a parent's approval or a slow payment. `Purchased` may follow, even days later.
    Pending,
    Failed,
    /// There is no store, it cannot be reached, or purchases are not allowed on this device.
    Unavailable,
}

impl Outcome {
    const ALL: [Outcome; 7] = [
        Outcome::Purchased,
        Outcome::Restored,
        Outcome::NothingToRestore,
        Outcome::Cancelled,
        Outcome::Pending,
        Outcome::Failed,
        Outcome::Unavailable,
    ];

    /// The number a [`RESULT`] signal carries, from 1. Part of the replay format.
    pub fn code(self) -> i64 {
        self as i64 + 1
    }

    /// The outcome with this [`Outcome::code`].
    pub fn from_code(code: i64) -> Option<Outcome> {
        Outcome::ALL.into_iter().find(|o| o.code() == code)
    }
}

/// The answer to [`Purchases::buy`] (`product` is set) or [`Purchases::restore`] (`product` is `None`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoreResult {
    pub product: Option<u32>,
    pub outcome: Outcome,
}

/// What the player owns, as far as the store has said. Keep one in the game's state, call
/// [`Purchases::update`] once at the start of each tick, and save and hash it with the rest
/// ([`Purchases::hash_into`]).
///
/// After a session starts or a save is loaded the store says everything again, which takes a few ticks. Until
/// [`Purchases::ready`], `owns` and `balance` are what the save remembered.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Purchases {
    status: u8,
    online: bool,
    busy: i64,
    owned: BTreeMap<u32, u32>,
    balances: BTreeMap<u32, u32>,
    result: Option<StoreResult>,
}

impl Purchases {
    /// Takes in this tick's signal, if it is the store's.
    pub fn update(&mut self, inputs: &Inputs) {
        self.result = None;
        self.online = inputs.net.is_some();
        let Some(signal) = inputs.signal else { return };
        let count = u32::try_from(signal.value.max(0)).unwrap_or(u32::MAX);
        match signal.kind {
            STATUS => self.status = count.min(2) as u8,
            OWNED => keep(&mut self.owned, signal.id, signal.value as u32),
            BALANCE => keep(&mut self.balances, signal.id, count),
            BUSY => self.busy = signal.value,
            RESULT => {
                self.result = Outcome::from_code(signal.value).map(|outcome| StoreResult {
                    product: signal.id.checked_sub(1),
                    outcome,
                });
            }
            _ => {}
        }
    }

    /// Whether the store has said everything it knows since the session started or a save was loaded.
    pub fn ready(&self) -> bool {
        self.status != 0
    }

    /// Whether things can be bought now, so a shop can be shown. False in an online match.
    pub fn open(&self) -> bool {
        self.status == 1 && !self.online
    }

    /// Whether the player owns an unlock, or a subscription that is active now.
    pub fn owns(&self, product: u32) -> bool {
        self.owned
            .get(&(product / 32))
            .is_some_and(|word| word >> (product % 32) & 1 == 1)
    }

    /// How many of a consumable are left to spend.
    pub fn balance(&self, product: u32) -> u32 {
        self.balances.get(&product).copied().unwrap_or(0)
    }

    /// Spends `n` of a consumable and returns true, or spends nothing and returns false when fewer are left, the
    /// store is not [`ready`](Purchases::ready) or this is an online match. Put what the player gets for it in the
    /// game's profile, not only in its state, or loading an older save would lose it and not the price.
    pub fn spend(&mut self, ctx: &mut TickCtx, product: u32, n: u32) -> bool {
        let left = self.balance(product).checked_sub(n);
        let (Some(left), Ok(value)) = (left, i32::try_from(n)) else {
            return false;
        };
        if !self.ready() || self.online {
            return false;
        }
        if n > 0 {
            keep(&mut self.balances, product, left);
            ctx.ask(SPEND, product, value);
        }
        true
    }

    /// Whether a purchase or a restore is under way.
    pub fn busy(&self) -> bool {
        self.busy != 0
    }

    /// The product being bought, if one is.
    pub fn waiting(&self) -> Option<u32> {
        u32::try_from(self.busy).ok()?.checked_sub(1)
    }

    /// The answer that arrived this tick, after the state it changed.
    pub fn result(&self) -> Option<StoreResult> {
        self.result
    }

    /// Opens the store's sheet for a product, a subscription included. Does nothing unless the shop is
    /// [`open`](Purchases::open) and not [`busy`](Purchases::busy).
    pub fn buy(&mut self, ctx: &mut TickCtx, product: u32) {
        if self.open() && !self.busy() {
            self.busy = i64::from(product) + 1;
            ctx.ask(BUY, product, 0);
        }
    }

    /// Brings back what the player bought before, on another device or before removing the app. The store may ask
    /// the player to sign in, so call it only when they press a button; stores require one that says so. Does
    /// nothing unless the shop is open and not busy.
    pub fn restore(&mut self, ctx: &mut TickCtx) {
        if self.open() && !self.busy() {
            self.busy = -1;
            ctx.ask(RESTORE, 0, 0);
        }
    }

    /// Opens the store's own screen for changing or cancelling a subscription. Does nothing unless the shop is
    /// open.
    pub fn manage(&mut self, ctx: &mut TickCtx) {
        if self.open() {
            ctx.ask(MANAGE, 0, 0);
        }
    }

    /// Adds everything the game can read here to its state hash.
    pub fn hash_into(&self, h: &mut StateHasher) {
        h.write_u32(u32::from(self.status) | u32::from(self.online) << 8);
        h.write_u32(self.busy as u32);
        h.write_u32((self.busy >> 32) as u32);
        for map in [&self.owned, &self.balances] {
            h.write_u32(map.len() as u32);
            for (&id, &value) in map {
                h.write_u32(id);
                h.write_u32(value);
            }
        }
        if let Some(result) = self.result {
            h.write_u32(result.product.map_or(0, |p| p.wrapping_add(1)));
            h.write_u32(result.outcome.code() as u32);
        }
    }
}

/// Zero is the same as nothing, so two players who own nothing hash the same whatever they were told.
fn keep(map: &mut BTreeMap<u32, u32>, id: u32, value: u32) {
    if value == 0 {
        map.remove(&id);
    } else {
        map.insert(id, value);
    }
}
