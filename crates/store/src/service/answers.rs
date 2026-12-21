use super::{Reach, StoreService};
use crate::StoreAnswer;

impl StoreService {
    /// Takes in one answer. True when the store went out of reach, so that one that says so without end is heard
    /// once a tick.
    pub(super) fn hear(&mut self, answer: StoreAnswer, now_ms: u64) -> bool {
        self.look_at_ms = 0;
        match answer {
            StoreAnswer::Products(listings) => {
                let known = |l: &crate::Listing| self.index(&l.product);
                self.listings = listings
                    .into_iter()
                    .filter_map(|l| Some((known(&l)?, l)))
                    .collect();
                self.heard[0] = true;
            }
            StoreAnswer::Owned(products) => {
                self.ledger.set_owned(products, now_ms);
                self.save();
                self.heard[1] = true;
            }
            StoreAnswer::Unavailable(why) => {
                if self.reach != Reach::Unavailable {
                    self.problems.push(format!("not available: {why}"));
                    self.reach = Reach::Unavailable;
                }
                return true;
            }
            _ => {}
        }
        if self.heard == [true; 2] {
            self.reach = Reach::Ready;
        }
        false
    }
}
