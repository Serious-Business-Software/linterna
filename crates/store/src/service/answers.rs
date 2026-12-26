use super::{Reach, StoreService};
use crate::{StoreAnswer, StoreRequest, TransactionId};
use game::purchases::{Outcome, Product, ProductKind};

impl StoreService {
    /// Takes in every answer that has arrived.
    pub(super) fn listen(&mut self, now_ms: u64) {
        while let Some(answer) = self.backend.poll() {
            if self.hear(answer, now_ms) {
                break;
            }
        }
    }

    /// Takes in one answer. True when the store went out of reach, so that one that says so without end is heard
    /// once a tick.
    fn hear(&mut self, answer: StoreAnswer, now_ms: u64) -> bool {
        self.look_at_ms = 0;
        match answer {
            StoreAnswer::Products(listings) => {
                let known = |l: &crate::Listing| self.index(&l.product);
                self.listings = listings
                    .into_iter()
                    .filter_map(|l| Some((known(&l)?, l)))
                    .collect();
                self.heard[0] = true;
                self.report_unlisted();
            }
            StoreAnswer::Owned(products) => {
                self.catch_up();
                self.ledger.set_owned(products, now_ms);
                self.save();
                self.heard[1] = true;
            }
            StoreAnswer::Bought {
                product,
                transaction,
                quantity,
            } => self.bought(&product, &transaction, quantity, now_ms),
            StoreAnswer::Finished(transaction) => {
                self.catch_up();
                self.ledger.finished(&transaction);
                self.save();
            }
            StoreAnswer::Ended { product, outcome } => self.ended(product, outcome, now_ms),
            StoreAnswer::Refunded(transaction) => {
                self.catch_up();
                if self.ledger.refunded(&transaction) {
                    self.save();
                }
            }
            StoreAnswer::Unavailable(why) => {
                if self.reach != Reach::Unavailable {
                    self.problems.push(format!("not available: {why}"));
                    self.reach = Reach::Unavailable;
                    self.heard = [false; 2];
                    self.reaching.restart(now_ms);
                }
                if let Some((product, _)) = self.current.take() {
                    self.tell(product, Outcome::Unavailable);
                }
                return true;
            }
        }
        if self.heard == [true; 2] {
            self.reach = Reach::Ready;
        }
        false
    }

    /// Logs once each product on sale that the store did not list, and so cannot be bought.
    fn report_unlisted(&mut self) {
        for (index, p) in (0..).zip(self.products).filter(|(_, p)| !p.retired) {
            if !self.listings.contains_key(&index) && self.strangers.insert(p.id.into()) {
                let id = p.id;
                let problem = format!("the store does not list {id:?}, so it cannot be bought");
                self.problems.push(problem);
            }
        }
    }

    /// Records a paid purchase, then finishes it with the store, then tells the game (rule 11).
    fn bought(&mut self, product: &str, transaction: &TransactionId, quantity: u32, now_ms: u64) {
        let Some(index) = self.index(product) else {
            if self.strangers.insert(product.into()) {
                self.problems.push(format!(
                    "a purchase of {product:?}, which this version does not sell, was left unfinished"
                ));
            }
            return;
        };
        self.catch_up();
        let new = self
            .ledger
            .bought(product, transaction, quantity.max(1), now_ms);
        if new {
            self.save();
        }
        if !self.unsaved {
            self.backend
                .begin(StoreRequest::Finish(transaction.clone()));
            self.finishing.restart(now_ms);
        }
        // An old consumable delivered again adds no units, and the player's new purchase may still be under way.
        let used = |p: &Product| p.kind == ProductKind::Consumable;
        let again = !new && self.product(index).is_some_and(used);
        let current = !again && matches!(self.current, Some((Some(p), _)) if p == index);
        if current {
            self.current = None;
        }
        if new || current {
            self.tell(Some(index), Outcome::Purchased);
        }
    }

    fn ended(&mut self, product: Option<String>, outcome: Outcome, now_ms: u64) {
        let index = product.as_deref().map(|p| self.index(p));
        let ended = match (self.current, index) {
            (Some((None, _)), None) => None,
            (Some((Some(current), _)), Some(Some(index))) if current == index => Some(index),
            _ => return,
        };
        self.current = None;
        let owns_any = self.products.iter().any(|p| self.ledger.owns(p, now_ms));
        let outcome = match (outcome, ended) {
            (Outcome::Restored, None) if !owns_any => Outcome::NothingToRestore,
            // Only `Bought` proves that something was paid for.
            (Outcome::Purchased, Some(_)) => Outcome::Failed,
            (outcome, _) => outcome,
        };
        self.tell(ended, outcome);
    }
}
