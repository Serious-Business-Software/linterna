//! What every [`StoreBackend`] must keep to. An adapter's own test calls [`check`]; for a real store, that is a run
//! by hand against its sandbox with an account that has bought nothing yet.

use crate::{StoreAnswer, StoreBackend, StoreRequest};
use game::purchases::{Outcome, Product, ProductKind};
use std::time::{Duration, Instant};

/// Runs every rule, or returns the first one broken. `products` must hold an unlock that is still sold. `open`
/// starts a session of the same player: it is called again to see what a restarted game hears. `choose` ends the
/// purchase sheet that is open, [`Outcome::Purchased`] or [`Outcome::Cancelled`]; by hand, it tells the person at
/// the device what to press. An answer may take `patience`.
pub fn check<B: StoreBackend>(
    products: &'static [Product],
    patience: Duration,
    mut open: impl FnMut() -> B,
    mut choose: impl FnMut(Outcome),
) -> Result<(), String> {
    let sold = products
        .iter()
        .find(|p| p.kind == ProductKind::Unlock && !p.retired);
    let sold = sold
        .ok_or("the list needs an unlock that is still sold")?
        .id;
    let mut store = Session::start(open(), products, patience)?;
    if store.owned.iter().any(|p| p == sold) {
        return Err(format!("the player must not own {sold} yet"));
    }

    store.buy(sold);
    choose(Outcome::Cancelled);
    store.wait(
        "a cancelled purchase must end as Cancelled",
        |answer| match answer {
            StoreAnswer::Ended {
                product: Some(product),
                outcome: Outcome::Cancelled,
            } => (product == sold).then_some(()),
            _ => None,
        },
    )?;

    store.buy(sold);
    choose(Outcome::Purchased);
    let paid = store.wait("a paid purchase must be Bought", bought(sold))?;

    // The game stopped before it finished the purchase.
    let mut store = Session::start(open(), products, patience)?;
    let again = store.wait("an unfinished purchase must be Bought again", bought(sold))?;
    if again != paid {
        return Err("a purchase delivered again must have the same transaction".into());
    }
    for _ in 0..2 {
        store.backend.begin(StoreRequest::Finish(paid.clone()));
        store.wait("every Finish must be answered with Finished", |answer| {
            matches!(answer, StoreAnswer::Finished(id) if *id == paid).then_some(())
        })?;
    }

    let mut store = Session::start(open(), products, patience)?;
    if !store.owned.iter().any(|p| p == sold) {
        return Err(format!("{sold} was paid for and must be listed as owned"));
    }
    store.backend.begin(StoreRequest::Restore);
    store.wait("a restore must end", |answer| {
        matches!(answer, StoreAnswer::Ended { product: None, .. }).then_some(())
    })?;
    if store.wait("", bought(sold)).is_ok() {
        return Err("a finished purchase must not be Bought again".into());
    }
    Ok(())
}

fn bought(product: &str) -> impl Fn(&StoreAnswer) -> Option<crate::TransactionId> + '_ {
    move |answer| match answer {
        StoreAnswer::Bought {
            product: p,
            transaction,
            ..
        } if p == product => Some(transaction.clone()),
        _ => None,
    }
}

struct Session<B> {
    backend: B,
    patience: Duration,
    owned: Vec<String>,
    /// Answers that came while another was waited for.
    early: Vec<StoreAnswer>,
}

impl<B: StoreBackend> Session<B> {
    /// Opens the store as a game does, and checks what it lists.
    fn start(backend: B, products: &'static [Product], patience: Duration) -> Result<Self, String> {
        let mut session = Session {
            backend,
            patience,
            owned: Vec::new(),
            early: Vec::new(),
        };
        session.backend.begin(StoreRequest::Products(products));
        session.backend.begin(StoreRequest::Refresh);
        let listings = session.wait("Products must be answered", |answer| match answer {
            StoreAnswer::Products(listings) => Some(listings.clone()),
            _ => None,
        })?;
        for product in products.iter().filter(|p| !p.retired) {
            let listing = listings.iter().find(|l| l.product == product.id);
            if listing.is_none_or(|l| l.price.is_empty()) {
                return Err(format!("the store has no price for {}", product.id));
            }
        }
        session.owned = session.wait(
            "Refresh must be answered with Owned",
            |answer| match answer {
                StoreAnswer::Owned(owned) => Some(owned.clone()),
                _ => None,
            },
        )?;
        Ok(session)
    }

    fn buy(&mut self, product: &str) {
        let product = product.into();
        self.backend.begin(StoreRequest::Buy { product });
    }

    /// The first answer `find` accepts, or the `rule` that is broken when none comes in time.
    fn wait<T>(
        &mut self,
        rule: &str,
        find: impl Fn(&StoreAnswer) -> Option<T>,
    ) -> Result<T, String> {
        if let Some((at, found)) =
            (self.early.iter().enumerate()).find_map(|(i, a)| Some((i, find(a)?)))
        {
            self.early.remove(at);
            return Ok(found);
        }
        let since = Instant::now();
        while since.elapsed() < self.patience {
            let Some(answer) = self.backend.poll() else {
                std::thread::sleep(Duration::from_millis(1));
                continue;
            };
            match find(&answer) {
                Some(found) => return Ok(found),
                None => self.early.push(answer),
            }
        }
        Err(rule.into())
    }
}
