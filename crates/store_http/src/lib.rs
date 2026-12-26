//! Non-blocking HTTP [`StoreBackend`] speaking `docs/store-protocol.md` on a background thread.

#![forbid(unsafe_code)]

use game::purchases::Outcome;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::sync::{Arc, atomic::AtomicBool, atomic::Ordering::SeqCst, mpsc};
use std::{fmt, thread, time::Duration};
use store::{Listing, StoreAnswer, StoreBackend, StoreRequest, TransactionId};

/// Default per-request HTTP timeout.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_BODY: u64 = 1 << 20;

/// Configuration for [`HttpStore`].
#[derive(Clone, PartialEq, Eq)]
pub struct HttpStoreConfig {
    pub base_url: String,
    pub game: String,
    pub bearer_token: Option<String>,
    pub timeout: Duration,
}

impl fmt::Debug for HttpStoreConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "HttpStoreConfig({:?}, {:?})", self.base_url, self.game)
    }
}

/// Non-blocking [`StoreBackend`] backed by an HTTP store server.
pub struct HttpStore {
    base_url: String,
    tx: Option<mpsc::Sender<StoreRequest>>,
    rx: mpsc::Receiver<StoreAnswer>,
    worker: Option<thread::JoinHandle<()>>,
    flags: Arc<[AtomicBool; 2]>, // [0]: closed, [1]: in_flight
}

impl fmt::Debug for HttpStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "HttpStore({})", self.base_url)
    }
}

impl HttpStore {
    /// Validates `cfg` and starts the background HTTP worker thread.
    pub fn new(mut cfg: HttpStoreConfig) -> Result<Self, String> {
        cfg.base_url = validate(&cfg)?;
        let base_url = cfg.base_url.clone();
        let b = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0);
        let agent: ureq::Agent = b
            .proxy(None)
            .timeout_global(Some(cfg.timeout))
            .build()
            .into();
        let ((req_tx, req_rx), (ans_tx, ans_rx)) = (mpsc::channel(), mpsc::channel());
        let flags = Arc::new([AtomicBool::new(false), AtomicBool::new(false)]);
        let wf = Arc::clone(&flags);
        let client = Client { cfg, agent };
        let worker = thread::Builder::new()
            .name("store-http".into())
            .spawn(move || {
                while let Ok(req) = req_rx.recv() {
                    wf[1].store(true, SeqCst);
                    if wf[0].load(SeqCst) {
                        break;
                    }
                    let ans = client
                        .exec(req)
                        .unwrap_or_else(|e| vec![StoreAnswer::Unavailable(e)]);
                    wf[1].store(false, SeqCst);
                    if ans.into_iter().any(|a| ans_tx.send(a).is_err()) {
                        return;
                    }
                }
            })
            .map_err(|e| format!("failed to start store worker: {e}"))?;
        let (tx, rx, worker) = (Some(req_tx), ans_rx, Some(worker));
        Ok(Self {
            base_url,
            tx,
            rx,
            worker,
            flags,
        })
    }
}

impl StoreBackend for HttpStore {
    fn id(&self) -> String {
        format!("http:{}", self.base_url)
    }
    fn begin(&mut self, req: StoreRequest) {
        if self.tx.as_ref().is_some_and(|tx| tx.send(req).is_err()) {
            self.tx = None;
        }
    }
    fn poll(&mut self) -> Option<StoreAnswer> {
        match self.rx.try_recv() {
            Ok(a) => Some(a),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.tx.take()?;
                Some(StoreAnswer::Unavailable("store worker stopped".into()))
            }
        }
    }
}

impl Drop for HttpStore {
    fn drop(&mut self) {
        self.flags[0].store(true, SeqCst);
        self.tx.take();
        if let Some(h) = self.worker.take()
            && !self.flags[1].load(SeqCst)
        {
            let _ = h.join();
        }
    }
}

fn validate(cfg: &HttpStoreConfig) -> Result<String, String> {
    let base = cfg.base_url.trim_end_matches('/');
    let rest = base
        .strip_prefix("https://")
        .or(base.strip_prefix("http://"));
    let host = rest.and_then(|r| r.split('/').next()).unwrap_or_default();
    let ctrl = |s: &str| s.bytes().any(|b| b.is_ascii_control());
    if host.is_empty() || host.contains('@') || base.contains(['?', '#', ' ']) || ctrl(base) {
        return Err("base_url must be a valid http:// or https:// origin".into());
    }
    let ok_game = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_');
    if !(1..=64).contains(&cfg.game.len()) || !cfg.game.bytes().all(ok_game) {
        return Err("game must be 1..=64 ASCII letters, digits, '-' or '_'".into());
    }
    if cfg.timeout.is_zero() {
        return Err("timeout must be greater than zero".into());
    }
    let tok = cfg.bearer_token.as_deref();
    if tok.is_some_and(|t| t.is_empty() || ctrl(t)) {
        return Err("bearer_token must be non-empty without control characters".into());
    }
    Ok(base.to_owned())
}

#[derive(Deserialize)]
struct ProductsResp {
    products: Vec<WireProduct>,
}
#[derive(Deserialize)]
struct WireProduct {
    product: String,
    title: String,
    price: String,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct OwnedResp {
    owned: Vec<String>,
    pending: Vec<PendingTx>,
}
#[derive(Deserialize)]
struct PendingTx {
    product: String,
    transaction: String,
    quantity: Option<u32>,
}
#[derive(Deserialize)]
struct CheckoutResp {
    outcome: String,
    transaction: Option<String>,
    quantity: Option<u32>,
}

struct Client {
    cfg: HttpStoreConfig,
    agent: ureq::Agent,
}

fn bought(product: String, tx: String, qty: Option<u32>) -> StoreAnswer {
    StoreAnswer::Bought {
        product,
        transaction: TransactionId(tx),
        quantity: qty.unwrap_or(1).max(1),
    }
}

impl Client {
    fn exec(&self, req: StoreRequest) -> Result<Vec<StoreAnswer>, String> {
        let g = &self.cfg.game;
        match req {
            StoreRequest::Products(_) => {
                let r: ProductsResp = self.json(&format!("/v1/store/products?game={g}"), None)?;
                let mut list = Vec::with_capacity(r.products.len());
                for w in r.products {
                    list.push(Listing {
                        product: w.product,
                        title: w.title,
                        price: w.price,
                    });
                }
                Ok(vec![StoreAnswer::Products(list)])
            }
            StoreRequest::Refresh => self.owned(false),
            StoreRequest::Restore => self.owned(true),
            StoreRequest::Buy { product } => Ok(vec![self.buy(product)]),
            StoreRequest::Finish(tx) => {
                let b = json!({"game": g, "transaction": tx.0});
                self.raw("/v1/store/finish", Some(b))
                    .map(|_| vec![StoreAnswer::Finished(tx)])
            }
            StoreRequest::Manage => self
                .raw("/v1/store/manage", Some(json!({"game": g})))
                .map(|_| Vec::new()),
        }
    }

    fn owned(&self, restore: bool) -> Result<Vec<StoreAnswer>, String> {
        let g = &self.cfg.game;
        let r: OwnedResp = if restore {
            self.json("/v1/store/restore", Some(json!({"game": g})))?
        } else {
            self.json(&format!("/v1/store/owned?game={g}"), None)?
        };
        let mut out = vec![StoreAnswer::Owned(r.owned)];
        for p in r.pending {
            if !p.product.is_empty() && !p.transaction.is_empty() {
                out.push(bought(p.product, p.transaction, p.quantity));
            }
        }
        if restore {
            out.push(ended(None, Outcome::Purchased));
        }
        Ok(out)
    }

    fn buy(&self, product: String) -> StoreAnswer {
        let b = json!({"game": self.cfg.game, "product": product});
        let outcome = match self.json::<CheckoutResp>("/v1/store/checkout", Some(b)) {
            Ok(r) if r.outcome == "purchased" => match r.transaction.filter(|t| !t.is_empty()) {
                Some(tx) => return bought(product, tx, r.quantity),
                None => Outcome::Failed,
            },
            Ok(r) => match r.outcome.as_str() {
                "cancelled" => Outcome::Cancelled,
                "pending" => Outcome::Pending,
                "unavailable" => Outcome::Unavailable,
                _ => Outcome::Failed,
            },
            Err(_) => Outcome::Failed,
        };
        ended(Some(product), outcome)
    }

    fn json<T: DeserializeOwned>(&self, p: &str, b: Option<Value>) -> Result<T, String> {
        let m = if b.is_some() { "POST" } else { "GET" };
        serde_json::from_slice(&self.raw(p, b)?)
            .map_err(|e| self.redact(format!("{m} {p}: invalid JSON: {e}")))
    }

    fn raw(&self, p: &str, body: Option<Value>) -> Result<Vec<u8>, String> {
        let m = if body.is_some() { "POST" } else { "GET" };
        let fail = |e: &dyn fmt::Display| self.redact(format!("{m} {p}: {e}"));
        let uri = format!("{}{p}", self.cfg.base_url);
        let mut req = ureq::http::Request::builder().method(m).uri(uri);
        if let Some(tok) = &self.cfg.bearer_token {
            req = req.header("Authorization", format!("Bearer {tok}"));
        }
        if body.is_some() {
            req = req.header("Content-Type", "application/json");
        }
        let bytes = body.map(|v| v.to_string()).unwrap_or_default().into_bytes();
        let req = req.body(bytes).map_err(|e| fail(&e))?;
        let mut resp = self.agent.run(req).map_err(|e| fail(&e))?;
        if !resp.status().is_success() {
            return Err(format!("{m} {p}: HTTP {}", resp.status().as_u16()));
        }
        let body = resp.body_mut().with_config().limit(MAX_BODY);
        body.read_to_vec().map_err(|e| fail(&e))
    }

    fn redact(&self, msg: String) -> String {
        let Some(tok) = &self.cfg.bearer_token else {
            return msg;
        };
        msg.replace(tok, "[redacted]")
    }
}

fn ended(product: Option<String>, outcome: Outcome) -> StoreAnswer {
    StoreAnswer::Ended { product, outcome }
}
