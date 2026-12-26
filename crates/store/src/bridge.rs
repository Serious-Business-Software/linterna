//! The store whose other half is platform code: Swift on Apple devices and Kotlin on Android, and later
//! JavaScript. Both sides
//! exchange one line of JSON for each request and answer, so the logic stays here, where recorded messages test it.

use crate::{Listing, StoreAnswer, StoreBackend, StoreRequest, TransactionId};
use game::purchases::{Outcome, Product, ProductKind};
use serde::{Deserialize, Serialize};
pub use services::Link;

/// A [`StoreBackend`] that talks to platform code over a [`Link`].
pub struct BridgeStore<L> {
    link: L,
    catalog: bool,
}

impl<L: Link> BridgeStore<L> {
    pub fn new(link: L) -> BridgeStore<L> {
        BridgeStore {
            link,
            catalog: false,
        }
    }

    /// For a store that must be told what kind each product is, as Google Play must: it lists them with their kinds,
    /// where [`BridgeStore::new`] lists only ids.
    pub fn with_catalog(link: L) -> BridgeStore<L> {
        BridgeStore {
            link,
            catalog: true,
        }
    }
}

impl<L: Link> StoreBackend for BridgeStore<L> {
    fn id(&self) -> String {
        self.link.name().into()
    }

    fn begin(&mut self, request: StoreRequest) {
        // Writing these can't fail: they hold only strings.
        if let Ok(message) = serde_json::to_string(&self.message(&request)) {
            self.link.send(message);
        }
    }

    fn poll(&mut self) -> Option<StoreAnswer> {
        self.link.receive().map(|message| read(&message))
    }
}

#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
enum Request<'a> {
    Products(Vec<&'a str>),
    Catalog(Vec<Sold>),
    Refresh,
    Buy(&'a str),
    Restore,
    Manage,
    Finish(&'a str),
}

/// A product as a store that knows nothing of the game's kinds is told of it.
#[derive(Serialize)]
struct Sold {
    product: &'static str,
    kind: &'static str,
    /// Subscriptions that replace each other.
    #[serde(skip_serializing_if = "Option::is_none")]
    group: Option<&'static str>,
}

impl From<&'static Product> for Sold {
    fn from(product: &'static Product) -> Sold {
        let (kind, group) = match product.kind {
            ProductKind::Unlock => ("unlock", None),
            ProductKind::Consumable => ("consumable", None),
            ProductKind::Subscription { group, .. } => ("subscription", Some(group)),
        };
        Sold {
            product: product.id,
            kind,
            group,
        }
    }
}

impl<L> BridgeStore<L> {
    fn message<'a>(&self, request: &'a StoreRequest) -> Request<'a> {
        match request {
            StoreRequest::Products(products) if self.catalog => {
                Request::Catalog(products.iter().map(Sold::from).collect())
            }
            StoreRequest::Products(products) => {
                Request::Products(products.iter().map(|p| p.id).collect())
            }
            StoreRequest::Refresh => Request::Refresh,
            StoreRequest::Buy { product } => Request::Buy(product),
            StoreRequest::Restore => Request::Restore,
            StoreRequest::Manage => Request::Manage,
            StoreRequest::Finish(transaction) => Request::Finish(&transaction.0),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Answer {
    Products(Vec<Shown>),
    Owned(Vec<String>),
    Bought {
        product: String,
        transaction: TransactionId,
        #[serde(default = "one")]
        quantity: u32,
    },
    Finished(TransactionId),
    Refunded(TransactionId),
    Ended {
        product: Option<String>,
        outcome: Ending,
    },
    Unavailable(String),
}

#[derive(Deserialize)]
struct Shown {
    product: String,
    title: String,
    price: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Ending {
    Purchased,
    Restored,
    NothingToRestore,
    Cancelled,
    Pending,
    Failed,
    Unavailable,
}

fn one() -> u32 {
    1
}

/// What `message` says. One that can't be read means this platform code and this engine don't understand each other.
fn read(message: &str) -> StoreAnswer {
    let answer = match serde_json::from_str(message) {
        Ok(answer) => answer,
        Err(why) => return StoreAnswer::Unavailable(format!("an unreadable message: {why}")),
    };
    match answer {
        Answer::Products(shown) => StoreAnswer::Products(
            shown
                .into_iter()
                .map(|s| Listing {
                    product: s.product,
                    title: s.title,
                    price: s.price,
                })
                .collect(),
        ),
        Answer::Owned(products) => StoreAnswer::Owned(products),
        Answer::Bought {
            product,
            transaction,
            quantity,
        } => StoreAnswer::Bought {
            product,
            transaction,
            quantity,
        },
        Answer::Finished(transaction) => StoreAnswer::Finished(transaction),
        Answer::Refunded(transaction) => StoreAnswer::Refunded(transaction),
        Answer::Ended { product, outcome } => StoreAnswer::Ended {
            product,
            outcome: match outcome {
                Ending::Purchased => Outcome::Purchased,
                Ending::Restored => Outcome::Restored,
                Ending::NothingToRestore => Outcome::NothingToRestore,
                Ending::Cancelled => Outcome::Cancelled,
                Ending::Pending => Outcome::Pending,
                Ending::Failed => Outcome::Failed,
                Ending::Unavailable => Outcome::Unavailable,
            },
        },
        Answer::Unavailable(why) => StoreAnswer::Unavailable(why),
    }
}
