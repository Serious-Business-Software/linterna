use crate::HttpStoreConfig;
use game::purchases::Outcome;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::fmt::Display;
use store::{Listing, StoreAnswer, TransactionId};

/// The largest answer read, so a broken server cannot exhaust memory.
const MAX_BODY: u64 = 1 << 20;

/// The requests of `docs/store-protocol.md`. Each blocks. An error says why for the developer's log, without the token.
pub struct Client {
    config: HttpStoreConfig,
    agent: ureq::Agent,
}

#[derive(Deserialize)]
struct Products {
    products: Vec<Priced>,
}

#[derive(Deserialize)]
struct Priced {
    product: String,
    title: String,
    price: String,
}

/// A page to open in the player's browser.
#[derive(Deserialize)]
pub struct Page {
    /// The server's name for the checkout; the customer page has none.
    #[serde(default)]
    pub checkout: String,
    pub url: String,
}

/// What the player has, from every store.
#[derive(Deserialize)]
pub struct Entitlements {
    owned: Vec<String>,
    #[serde(default)]
    unfinished: Vec<Paid>,
    #[serde(default)]
    checkouts: Vec<Unpaid>,
}

/// A paid purchase the game has not finished yet.
#[derive(Deserialize)]
struct Paid {
    product: String,
    transaction: TransactionId,
    #[serde(default = "one")]
    quantity: u32,
    checkout: Option<String>,
}

/// A checkout that ended, and how, when nothing was paid.
#[derive(Deserialize)]
struct Unpaid {
    checkout: String,
    state: String,
}

fn one() -> u32 {
    1
}

impl Entitlements {
    /// How `checkout` ended, or `None` while it is open.
    pub fn end_of(&self, checkout: &str) -> Option<Outcome> {
        let paid = |p: &Paid| p.checkout.as_deref() == Some(checkout);
        if self.unfinished.iter().any(paid) {
            return Some(Outcome::Purchased);
        }
        let ended = self.checkouts.iter().find(|c| c.checkout == checkout)?;
        match ended.state.as_str() {
            "cancelled" => Some(Outcome::Cancelled),
            "failed" => Some(Outcome::Failed),
            "pending" => Some(Outcome::Pending),
            _ => None,
        }
    }

    pub fn answers(self) -> Vec<StoreAnswer> {
        let bought = self.unfinished.into_iter().map(|paid| StoreAnswer::Bought {
            product: paid.product,
            transaction: paid.transaction,
            quantity: paid.quantity,
        });
        std::iter::once(StoreAnswer::Owned(self.owned))
            .chain(bought)
            .collect()
    }
}

/// A request that did not work, and the status if there was an answer.
struct Fault {
    status: Option<u16>,
    why: String,
}

impl From<Fault> for String {
    fn from(fault: Fault) -> String {
        fault.why
    }
}

impl Client {
    pub fn new(config: HttpStoreConfig) -> Client {
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            // The connection is direct: proxy environment variables must not reroute the token.
            .proxy(None)
            .timeout_global(Some(config.timeout))
            .build()
            .into();
        Client { config, agent }
    }

    pub fn products(&self) -> Result<Vec<Listing>, String> {
        let listed: Products = self.json("products", None)?;
        let listing = |p: Priced| Listing {
            product: p.product,
            title: p.title,
            price: p.price,
        };
        // Without a price there is nothing to agree to.
        let priced = listed.products.into_iter().filter(|p| !p.price.is_empty());
        Ok(priced.map(listing).collect())
    }

    pub fn entitlements(&self) -> Result<Entitlements, String> {
        Ok(self.json("entitlements", None)?)
    }

    pub fn finish(&self, transaction: &TransactionId) -> Result<(), String> {
        let body = json!({ "transaction": transaction });
        self.send("finish", Some(body))?;
        Ok(())
    }

    /// Starts a checkout, or `None` if the server will not sell the product.
    pub fn checkout(&self, product: &str) -> Result<Option<Page>, String> {
        match self.json("checkout", Some(json!({ "product": product }))) {
            Err(Fault {
                status: Some(400 | 402 | 404..=407 | 409..=428 | 430..=499),
                ..
            }) => Ok(None),
            Ok(Page { checkout, .. }) if checkout.is_empty() => {
                Err("checkout: the server gave it no name".into())
            }
            page => Ok(Some(page?)),
        }
    }

    /// The payment provider's page for the player's subscriptions, if there is one.
    pub fn manage(&self) -> Result<Option<Page>, String> {
        match self.json("manage", Some(json!({}))) {
            Err(Fault {
                status: Some(404), ..
            }) => Ok(None),
            page => Ok(Some(page?)),
        }
    }

    fn json<T: DeserializeOwned>(&self, path: &str, body: Option<Value>) -> Result<T, Fault> {
        let bytes = self.send(path, body)?;
        serde_json::from_slice(&bytes).map_err(|e| self.why(path, &e))
    }

    /// Sends one request about the game, a `POST` if there is a body, and returns what a success answered.
    fn send(&self, path: &str, body: Option<Value>) -> Result<Vec<u8>, Fault> {
        let (url, game) = (&self.config.url, &self.config.game);
        let mut request = ureq::http::Request::builder()
            .method(if body.is_some() { "POST" } else { "GET" })
            .uri(format!("{url}/v1/games/{game}/{path}"));
        if let Some(token) = &self.config.token {
            request = request.header("Authorization", format!("Bearer {token}"));
        }
        if body.is_some() {
            request = request.header("Content-Type", "application/json");
        }
        let body = body.map(|b| b.to_string().into_bytes()).unwrap_or_default();
        let request = request.body(body).map_err(|e| self.why(path, &e))?;
        let mut answer = self.agent.run(request).map_err(|e| self.why(path, &e))?;
        if !answer.status().is_success() {
            let status = answer.status().as_u16();
            return Err(Fault {
                status: Some(status),
                ..self.why(path, &status)
            });
        }
        let body = answer.body_mut().with_config().limit(MAX_BODY);
        body.read_to_vec().map_err(|e| self.why(path, &e))
    }

    fn why(&self, path: &str, error: &dyn Display) -> Fault {
        let why = format!("{path}: {error}");
        let why = match &self.config.token {
            Some(token) => why.replace(token.as_str(), ".."),
            None => why,
        };
        Fault { status: None, why }
    }
}
