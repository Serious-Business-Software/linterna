use crate::TransactionId;
use game::purchases::{Product, ProductKind};
use game::save::{SaveStore, seal, sealed_hash};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// How long a subscription stays active without hearing from the store: 30 days.
const OFFLINE_MS: u64 = 30 * 24 * 60 * 60 * 1000;

/// What this device knows of a player's purchases, kept in a slot of its own so that neither a save nor a new
/// profile can change it. Every transaction is remembered by the store's id, so one that is delivered again, as an
/// unfinished one is after a crash, counts once.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ledger {
    /// The unlocks and subscriptions the store last listed, and those bought since.
    owned: BTreeSet<String>,
    /// When the store last said what is owned.
    checked_at_ms: u64,
    /// Units of each consumable ever spent.
    spent: BTreeMap<String, u64>,
    transactions: BTreeMap<TransactionId, Transaction>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Transaction {
    /// Empty when only its refund was heard.
    product: String,
    units: u32,
    finished: bool,
    refunded: bool,
}

impl Ledger {
    /// The slot of `game`'s ledger: games that share a saves folder never share one.
    pub fn slot(game: &str) -> String {
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
        let name: String = game
            .chars()
            .map(|c| if plain(c) { c } else { '_' })
            .collect();
        format!("linterna-store-{name}")
    }

    /// `game`'s ledger in `slots`; an empty one if there is none. One that is damaged is set aside under a new
    /// name, and the text returned with the empty ledger says so.
    pub fn load(slots: &mut dyn SaveStore, game: &str) -> (Ledger, Option<String>) {
        Ledger::read(slots, game)
            .unwrap_or_else(|why| (Ledger::default(), Some(format!("the ledger: {why}"))))
    }

    /// [`Ledger::load`], with an error when there is a ledger that could be neither read nor set aside, and so must
    /// not be replaced.
    pub(crate) fn read(
        slots: &mut dyn SaveStore,
        game: &str,
    ) -> Result<(Ledger, Option<String>), String> {
        let slot = Ledger::slot(game);
        let Some(text) = slots.read(&slot)? else {
            return Ok((Ledger::default(), None));
        };
        if sealed_hash(&text).is_some()
            && let Ok(ledger) = serde_json::from_str(&text)
        {
            return Ok((ledger, None));
        }
        let aside = set_aside(slots, &slot, &text)
            .map_err(|why| format!("damaged, and could not be set aside: {why}"))?;
        let problem = format!(
            "the ledger is damaged and was set aside as {aside}: unlocks and subscriptions come back from the store, \
             but balances do not"
        );
        Ok((Ledger::default(), Some(problem)))
    }

    /// Takes in what another copy of this ledger knows, such as the one that the same game in another window or tab
    /// has written since: every transaction of either, the most that was spent, and the newer list of what is owned.
    pub fn merge(&mut self, other: Ledger) {
        for (id, theirs) in other.transactions {
            let ours = self.transactions.entry(id).or_insert(theirs.clone());
            ours.finished |= theirs.finished;
            ours.refunded |= theirs.refunded;
        }
        for (product, units) in other.spent {
            let ours = self.spent.entry(product).or_default();
            *ours = units.max(*ours);
        }
        if other.checked_at_ms > self.checked_at_ms {
            self.set_owned(other.owned.into_iter().collect(), other.checked_at_ms);
        }
    }

    /// Replaces `game`'s ledger in `slots` in one step.
    pub fn save(&self, slots: &mut dyn SaveStore, game: &str) -> Result<(), String> {
        let body = serde_json::to_string(self).map_err(|e| e.to_string())?;
        slots.write(&Ledger::slot(game), &seal(&body))
    }

    /// Notes a paid transaction for `units` of a product; false if it was known already, or refunded.
    pub fn bought(
        &mut self,
        product: &str,
        transaction: &TransactionId,
        units: u32,
        now_ms: u64,
    ) -> bool {
        if self.transactions.contains_key(transaction) {
            return false;
        }
        let new = Transaction {
            product: product.into(),
            units,
            finished: false,
            refunded: false,
        };
        self.transactions.insert(transaction.clone(), new);
        self.owned.insert(product.into());
        self.checked_at_ms = self.checked_at_ms.max(now_ms);
        true
    }

    /// The store has confirmed that the transaction is finished and will not deliver it again.
    pub fn finished(&mut self, transaction: &TransactionId) {
        if let Some(known) = self.transactions.get_mut(transaction) {
            known.finished = true;
        }
    }

    /// The transactions the store must still be told are finished.
    pub fn unfinished(&self) -> impl Iterator<Item = &TransactionId> {
        let open = |t: &Transaction| !t.finished && !t.refunded;
        self.transactions
            .iter()
            .filter(move |(_, t)| open(t))
            .map(|(id, _)| id)
    }

    /// Takes back what a transaction gave; false if that was done already. One that is not known yet is noted, so
    /// it gives nothing if it is delivered later.
    pub fn refunded(&mut self, transaction: &TransactionId) -> bool {
        let known = self
            .transactions
            .entry(transaction.clone())
            .or_insert(Transaction {
                product: String::new(),
                units: 0,
                finished: true,
                refunded: false,
            });
        if std::mem::replace(&mut known.refunded, true) {
            return false;
        }
        self.owned.remove(&known.product);
        true
    }

    /// Takes the store's full list of what is owned. A purchase the store has not confirmed yet stays, since the
    /// list may be older.
    pub fn set_owned(&mut self, products: Vec<String>, now_ms: u64) {
        self.owned = products.into_iter().collect();
        self.checked_at_ms = now_ms;
        let open = self
            .transactions
            .values()
            .filter(|t| !t.finished && !t.refunded);
        self.owned.extend(open.map(|t| t.product.clone()));
    }

    /// Whether an unlock is owned or a subscription is active. Without news from the store an unlock lasts, and a
    /// subscription lasts 30 days.
    pub fn owns(&self, product: &Product, now_ms: u64) -> bool {
        self.owned.contains(product.id)
            && match product.kind {
                ProductKind::Unlock => true,
                ProductKind::Consumable => false,
                ProductKind::Subscription { .. } => {
                    now_ms.saturating_sub(self.checked_at_ms) <= OFFLINE_MS
                }
            }
    }

    /// How many units of a consumable are left.
    pub fn balance(&self, product: &str) -> u32 {
        let paid = |t: &&Transaction| t.product == product && !t.refunded;
        let bought: u64 = self
            .transactions
            .values()
            .filter(paid)
            .map(|t| u64::from(t.units))
            .sum();
        let left = bought.saturating_sub(self.spent.get(product).copied().unwrap_or(0));
        u32::try_from(left).unwrap_or(u32::MAX)
    }

    /// Spends up to `units` of a consumable and returns how many are left.
    pub fn spend(&mut self, product: &str, units: u32) -> u32 {
        let left = self.balance(product);
        let units = units.min(left);
        if units > 0 {
            *self.spent.entry(product.into()).or_default() += u64::from(units);
        }
        left - units
    }
}

/// Moves a slot's text to the first free name beside it, and returns that name.
fn set_aside(slots: &mut dyn SaveStore, slot: &str, text: &str) -> Result<String, String> {
    for n in 1..=1000 {
        let aside = match n {
            1 => format!("{slot}-unreadable"),
            n => format!("{slot}-unreadable-{n}"),
        };
        if slots.read(&aside)?.is_none() {
            slots.write(&aside, text)?;
            slots.remove(slot)?;
            return Ok(aside);
        }
    }
    Err("there are 1000 copies already".into())
}
