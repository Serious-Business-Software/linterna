use crate::{Listing, StoreAnswer, StoreBackend, StoreRequest, TransactionId};
use game::purchases::{Outcome, Product, ProductKind};
use game::save::SaveStore;
use serde::{Deserialize, Serialize};
use services::Sheet;
use std::collections::{BTreeSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// A store that takes no money. Its clones share one player, so a test or a host can keep one and choose how each
/// purchase ends, or undo it later. It exists only in debug builds and with the `test-store` feature.
#[derive(Clone, Default)]
pub struct TestStore(Arc<Mutex<Inner>>);

#[derive(Default)]
struct Inner {
    products: &'static [Product],
    player: Player,
    /// The product whose sheet is open.
    asking: Option<&'static Product>,
    /// The sheet for undoing purchases is open.
    managing: bool,
    /// How every purchase ends, instead of asking.
    always: Option<Outcome>,
    offline: bool,
    answers: VecDeque<StoreAnswer>,
    kept: Option<(Box<dyn SaveStore + Send>, String)>,
}

/// What a real store would know about the player.
#[derive(Default, Serialize, Deserialize)]
struct Player {
    owned: BTreeSet<String>,
    /// Every purchase: its number, the product, and whether it is finished.
    purchases: Vec<(u32, String, bool)>,
    /// Purchases that wait for an approval.
    pending: Vec<String>,
    /// How many purchases there ever were: a refunded one's number is not used again.
    #[serde(default)]
    bought: u32,
}

impl TestStore {
    /// A store with a new player, who owns nothing. It is for tests: a game that is played again needs
    /// [`TestStore::kept_in`], since this one's purchases have the same names each time.
    pub fn new() -> TestStore {
        TestStore::default()
    }

    /// A store whose player is kept in a slot of `slots`, so that purchases outlive the game's process.
    pub fn kept_in(slots: impl SaveStore + Send + 'static, game: &str) -> TestStore {
        let slot = format!("linterna-test-{}", crate::Ledger::slot(game));
        let store = TestStore::default();
        store.inner().kept = Some((Box::new(slots), slot));
        store
    }

    /// The same store, ending every purchase this way at once instead of waiting for [`TestStore::answer`].
    pub fn answering(self, outcome: Outcome) -> TestStore {
        self.inner().always = Some(outcome);
        self
    }

    /// The product whose purchase waits for [`TestStore::answer`].
    pub fn asking(&self) -> Option<&'static Product> {
        self.inner().asking
    }

    /// Ends the purchase that is waiting. Nothing if there is none.
    pub fn answer(&self, outcome: Outcome) {
        self.player().answer(outcome);
    }

    /// Approves every purchase that ended as [`Outcome::Pending`].
    pub fn approve_pending(&self) {
        let mut inner = self.player();
        for product in std::mem::take(&mut inner.player.pending) {
            inner.pay(product);
        }
    }

    /// Gives the money for every purchase of a product back.
    pub fn refund(&self, product: &str) {
        let mut inner = self.player();
        let ours = |p: &(u32, String, bool)| p.1 == product;
        let refunded: Vec<_> = inner.player.purchases.extract_if(.., |p| ours(p)).collect();
        inner
            .answers
            .extend(refunded.iter().map(|p| StoreAnswer::Refunded(name(p.0))));
        inner.lose(product);
    }

    /// Ends a subscription.
    pub fn expire(&self, product: &str) {
        self.player().lose(product);
    }

    /// Cuts the store off, or brings it back.
    pub fn offline(&self, offline: bool) {
        self.inner().offline = offline;
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// [`TestStore::inner`] with the player as another window or tab may have left them.
    fn player(&self) -> MutexGuard<'_, Inner> {
        let mut inner = self.inner();
        if let Some((slots, slot)) = &inner.kept
            && let Ok(Some(text)) = slots.read(slot)
            && let Ok(player) = serde_json::from_str(&text)
        {
            inner.player = player;
        }
        inner
    }
}

const FREE: &str = "No money is taken: this build has no real store.";

/// What a button of the pretend store's sheets does.
enum Choice {
    End(Outcome),
    Refund(&'static str),
    Expire(&'static str),
    Approve,
    Close,
}

fn name(purchase: u32) -> TransactionId {
    TransactionId(format!("test-{purchase}"))
}

impl Inner {
    /// The buttons of the sheet that is open, the purchase's before the other.
    fn choices(&self) -> Vec<(String, Choice)> {
        if self.asking.is_some() {
            return vec![
                ("Buy".into(), Choice::End(Outcome::Purchased)),
                ("Cancel".into(), Choice::End(Outcome::Cancelled)),
                ("Leave pending".into(), Choice::End(Outcome::Pending)),
                ("Fail".into(), Choice::End(Outcome::Failed)),
            ];
        }
        let mut all = Vec::new();
        for p in self.products.iter().filter(|_| self.managing) {
            let paid = self.player.purchases.iter().any(|(_, id, _)| id == p.id);
            match p.kind {
                ProductKind::Subscription { .. } if self.player.owned.contains(p.id) => {
                    all.push((format!("End {}", p.title), Choice::Expire(p.id)));
                }
                ProductKind::Unlock | ProductKind::Consumable if paid => {
                    all.push((format!("Refund {}", p.title), Choice::Refund(p.id)));
                }
                _ => {}
            }
        }
        if self.managing && !self.player.pending.is_empty() {
            all.push(("Approve what is pending".into(), Choice::Approve));
        }
        if self.managing {
            all.push(("Close".into(), Choice::Close));
        }
        all
    }

    fn answer(&mut self, outcome: Outcome) {
        let Some(product) = self.asking.take() else {
            return;
        };
        if outcome == Outcome::Purchased {
            return self.pay(product.id.into());
        }
        if outcome == Outcome::Pending {
            self.player.pending.push(product.id.into());
            self.keep();
        }
        self.answers.push_back(StoreAnswer::Ended {
            product: Some(product.id.into()),
            outcome,
        });
    }

    fn pay(&mut self, product: String) {
        let sold = self.products.iter().find(|p| p.id == product);
        let group = |p: &Product| match p.kind {
            ProductKind::Subscription { group, .. } => Some(group),
            _ => None,
        };
        if let Some(new) = sold.and_then(group) {
            // One subscription of a group at a time: a new one replaces the old.
            for old in self.products.iter().filter(|p| group(p) == Some(new)) {
                self.player.owned.remove(old.id);
            }
        }
        if sold.is_none_or(|p| p.kind != ProductKind::Consumable) {
            self.player.owned.insert(product.clone());
        }
        self.player.bought += 1;
        let number = self.player.bought;
        self.player.purchases.push((number, product, false));
        self.keep();
        self.list();
        self.deliver();
    }

    /// Says every purchase that is not finished, as real stores do.
    fn deliver(&mut self) {
        let open = self.player.purchases.iter().filter(|p| !p.2);
        self.answers
            .extend(open.map(|(number, product, _)| StoreAnswer::Bought {
                product: product.clone(),
                transaction: name(*number),
                quantity: 1,
            }));
    }

    fn list(&mut self) {
        let owned = self.player.owned.iter().cloned().collect();
        self.answers.push_back(StoreAnswer::Owned(owned));
    }

    fn lose(&mut self, product: &str) {
        self.player.owned.remove(product);
        self.keep();
        self.list();
    }

    fn keep(&mut self) {
        if let Some((slots, slot)) = &mut self.kept
            && let Ok(text) = serde_json::to_string(&self.player)
        {
            // A player who can't be kept lives as long as the game: a lost pretend purchase costs nobody anything.
            if slots.write(slot, &text).is_err() {
                self.kept = None;
            }
        }
    }
}

impl StoreBackend for TestStore {
    fn id(&self) -> String {
        "test".into()
    }

    fn begin(&mut self, request: StoreRequest) {
        let mut inner = self.player();
        if inner.offline {
            let why = "the pretend store is offline".into();
            return inner.answers.push_back(StoreAnswer::Unavailable(why));
        }
        match request {
            StoreRequest::Products(products) => {
                // A session begins here, so nothing it was not there to hear is left.
                inner.answers.clear();
                inner.products = products;
                let listing = |p: &Product| Listing {
                    product: p.id.into(),
                    title: p.title.into(),
                    price: p.test_price.into(),
                };
                let sold = products
                    .iter()
                    .filter(|p| !p.retired)
                    .map(listing)
                    .collect();
                inner.answers.push_back(StoreAnswer::Products(sold));
            }
            StoreRequest::Refresh => {
                inner.list();
                inner.deliver();
            }
            StoreRequest::Buy { product } => {
                inner.asking = inner.products.iter().find(|p| p.id == product);
                if let Some(outcome) = inner.always {
                    inner.answer(outcome);
                }
            }
            StoreRequest::Restore => {
                inner.list();
                inner.answers.push_back(StoreAnswer::Ended {
                    product: None,
                    outcome: Outcome::Restored,
                });
            }
            StoreRequest::Manage => inner.managing = true,
            StoreRequest::Finish(transaction) => {
                let known = |p: &&mut (u32, String, bool)| name(p.0) == transaction;
                if let Some(purchase) = inner.player.purchases.iter_mut().find(known) {
                    purchase.2 = true;
                }
                inner.keep();
                inner.answers.push_back(StoreAnswer::Finished(transaction));
            }
        }
    }

    fn poll(&mut self) -> Option<StoreAnswer> {
        self.inner().answers.pop_front()
    }

    fn sheet(&self) -> Option<Sheet> {
        let inner = self.inner();
        let lines = match inner.asking {
            Some(p) => vec![format!("{} for {}", p.title, p.test_price), FREE.into()],
            None if inner.managing => vec!["What you bought here".into(), FREE.into()],
            None => return None,
        };
        Some(Sheet {
            title: "Pretend store".into(),
            lines,
            choices: inner.choices().into_iter().map(|c| c.0).collect(),
        })
    }

    fn choose(&mut self, choice: usize) {
        let Some((_, choice)) = self.inner().choices().into_iter().nth(choice) else {
            return;
        };
        match choice {
            Choice::End(outcome) => self.answer(outcome),
            Choice::Refund(product) => self.refund(product),
            Choice::Expire(product) => self.expire(product),
            Choice::Approve => self.approve_pending(),
            Choice::Close => self.inner().managing = false,
        }
    }
}
