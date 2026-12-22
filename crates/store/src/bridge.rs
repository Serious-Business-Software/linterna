//! The store whose other half is platform code: Swift on Apple devices, and later Kotlin and JavaScript. Both sides
//! exchange one line of JSON for each request and answer, so the logic stays here, where recorded messages test it.

use crate::{Listing, StoreAnswer, StoreBackend, StoreRequest, TransactionId};
use game::purchases::Outcome;
use serde::{Deserialize, Serialize};

/// A channel to the platform code. Neither method may block.
pub trait Link: Send {
    /// Names the store, such as `app-store`.
    fn name(&self) -> &'static str;
    fn send(&mut self, message: String);
    /// The next message the platform code sent.
    fn receive(&mut self) -> Option<String>;
}

impl Link for Box<dyn Link> {
    fn name(&self) -> &'static str {
        (**self).name()
    }

    fn send(&mut self, message: String) {
        (**self).send(message);
    }

    fn receive(&mut self) -> Option<String> {
        (**self).receive()
    }
}

/// A [`StoreBackend`] that talks to platform code over a [`Link`].
pub struct BridgeStore<L>(L);

impl<L: Link> BridgeStore<L> {
    pub fn new(link: L) -> BridgeStore<L> {
        BridgeStore(link)
    }
}

impl<L: Link> StoreBackend for BridgeStore<L> {
    fn id(&self) -> String {
        self.0.name().into()
    }

    fn begin(&mut self, request: StoreRequest) {
        // Writing these can't fail: they hold only strings.
        if let Ok(message) = serde_json::to_string(&Request::from(&request)) {
            self.0.send(message);
        }
    }

    fn poll(&mut self) -> Option<StoreAnswer> {
        self.0.receive().map(|message| read(&message))
    }
}

#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
enum Request<'a> {
    Products(Vec<&'a str>),
    Refresh,
    Buy(&'a str),
    Restore,
    Manage,
    Finish(&'a str),
}

impl<'a> From<&'a StoreRequest> for Request<'a> {
    fn from(request: &'a StoreRequest) -> Request<'a> {
        match request {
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
