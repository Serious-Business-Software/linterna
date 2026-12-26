use crate::HttpStoreConfig;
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

/// What the player has, from every store.
#[derive(Deserialize)]
pub struct Entitlements {
    owned: Vec<String>,
    #[serde(default)]
    unfinished: Vec<Paid>,
}

/// A paid purchase the game has not finished yet.
#[derive(Deserialize)]
struct Paid {
    product: String,
    transaction: TransactionId,
    #[serde(default = "one")]
    quantity: u32,
}

fn one() -> u32 {
    1
}

impl Entitlements {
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
        self.json("entitlements", None)
    }

    pub fn finish(&self, transaction: &TransactionId) -> Result<(), String> {
        let body = json!({ "transaction": transaction });
        self.send("finish", Some(body))?;
        Ok(())
    }

    fn json<T: DeserializeOwned>(&self, path: &str, body: Option<Value>) -> Result<T, String> {
        let bytes = self.send(path, body)?;
        serde_json::from_slice(&bytes).map_err(|e| self.why(path, &e))
    }

    /// Sends one request about the game, a `POST` if there is a body, and returns what a success answered.
    fn send(&self, path: &str, body: Option<Value>) -> Result<Vec<u8>, String> {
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
            return Err(self.why(path, &status));
        }
        let body = answer.body_mut().with_config().limit(MAX_BODY);
        body.read_to_vec().map_err(|e| self.why(path, &e))
    }

    fn why(&self, path: &str, error: &dyn Display) -> String {
        let why = format!("{path}: {error}");
        match &self.config.token {
            Some(token) => why.replace(token.as_str(), ".."),
            None => why,
        }
    }
}
