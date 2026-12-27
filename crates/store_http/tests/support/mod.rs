//! A small store server on this machine, and what the tests share.
#![allow(dead_code)]

use game::purchases::Product;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use store::{StoreAnswer, StoreBackend};
use store_http::{HttpStore, HttpStoreConfig};

pub const TOKEN: &str = "very-secret-token";
pub static PRODUCTS: [Product; 3] = [
    Product::unlock("full", "Full game", "").test_price("$4.99"),
    Product::consumable("gems", "Gems", ""),
    Product::unlock("old", "Old", "").retired(),
];

/// What the server knows of its one player, and what it was asked.
#[derive(Default)]
pub struct State {
    pub owned: Vec<String>,
    /// Paid purchases the game has not finished.
    pub unfinished: Vec<Value>,
    /// Checkouts that ended without a payment.
    pub checkouts: Vec<Value>,
    pub opened: u32,
    /// Every request, such as `GET /v1/games/garden/products`, with its body.
    pub asked: Vec<(String, Value)>,
    /// Answers to give instead, by the end of the path.
    pub instead: Vec<(&'static str, u16, String)>,
}

#[derive(Clone)]
pub struct Server {
    pub url: String,
    state: Arc<Mutex<State>>,
}

impl Server {
    /// Starts one. Its thread lives as long as the test's process.
    pub fn start() -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let state = Arc::new(Mutex::new(State::default()));
        let shared = Arc::clone(&state);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let state = Arc::clone(&shared);
                std::thread::spawn(move || while serve(&stream, &state).is_some() {});
            }
        });
        Server { url, state }
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    /// The player pays for `product`, in the checkout `checkout` if there is one.
    pub fn pay(&self, product: &str, checkout: Option<&str>) -> String {
        let mut state = self.state();
        let transaction = format!("tx-{}", state.unfinished.len() + state.asked.len());
        if product != "gems" {
            state.owned.push(product.into());
        }
        state.unfinished.push(json!({
            "product": product, "transaction": transaction, "quantity": 2, "checkout": checkout,
        }));
        transaction
    }

    /// Answers requests whose path ends in `path` with this from now on.
    pub fn instead(&self, path: &'static str, status: u16, body: &str) {
        self.state().instead.insert(0, (path, status, body.into()));
    }

    pub fn config(&self) -> HttpStoreConfig {
        HttpStoreConfig {
            token: Some(TOKEN.into()),
            timeout: Duration::from_secs(5),
            ..HttpStoreConfig::new(self.url.as_str(), "garden")
        }
    }

    /// The requests so far whose line ends in `path`.
    pub fn asked(&self, path: &str) -> Vec<Value> {
        let state = self.state();
        let ours = state.asked.iter().filter(|(line, _)| line.ends_with(path));
        ours.map(|(_, body)| body.clone()).collect()
    }
}

fn serve(stream: &TcpStream, state: &Mutex<State>) -> Option<()> {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).ok().filter(|n| *n > 0)?;
    let line = line.trim_end().trim_end_matches(" HTTP/1.1").to_owned();
    let (mut length, mut signed_in) = (0, false);
    loop {
        let mut header = String::new();
        reader.read_line(&mut header).ok().filter(|n| *n > 0)?;
        let Some((name, value)) = header.trim_end().split_once(": ") else {
            break;
        };
        match name.to_ascii_lowercase().as_str() {
            "content-length" => length = value.parse().ok()?,
            "authorization" => signed_in = value == format!("Bearer {TOKEN}"),
            _ => {}
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    let body = serde_json::from_slice(&body).unwrap_or_default();
    let (status, answer) = if signed_in {
        answer(&line, body, &mut state.lock().unwrap())
    } else {
        (401, json!({ "error": "unauthorized" }).to_string())
    };
    let length = answer.len();
    let head =
        format!("HTTP/1.1 {status} -\r\nContent-Length: {length}\r\nLocation: /elsewhere\r\n\r\n");
    (&*stream)
        .write_all(format!("{head}{answer}").as_bytes())
        .ok()
}

fn answer(line: &str, body: Value, state: &mut State) -> (u16, String) {
    state.asked.push((line.into(), body.clone()));
    if let Some((_, status, text)) = state.instead.iter().find(|i| line.ends_with(i.0)) {
        return (*status, text.clone());
    }
    let answer = match line {
        "GET /v1/games/garden/products" => json!({ "products": [
            { "product": "full", "title": "Full game", "price": "4,99 €" },
            { "product": "gems", "title": "Gems", "price": "" },
        ]}),
        "GET /v1/games/garden/entitlements" => json!({
            "owned": state.owned, "unfinished": state.unfinished, "checkouts": state.checkouts,
        }),
        "POST /v1/games/garden/checkout" => {
            state.opened += 1;
            let id = format!("co-{}", state.opened);
            json!({ "url": format!("https://pay.example/{id}"), "checkout": id })
        }
        "POST /v1/games/garden/finish" => {
            state
                .unfinished
                .retain(|t| t["transaction"] != body["transaction"]);
            json!({})
        }
        "POST /v1/games/garden/manage" => json!({ "url": "https://pay.example/customer" }),
        _ => return (404, json!({ "error": "not_found" }).to_string()),
    };
    (200, answer.to_string())
}

/// The next answer, which must come within five seconds.
pub fn next(store: &mut HttpStore) -> StoreAnswer {
    let since = Instant::now();
    while since.elapsed() < Duration::from_secs(5) {
        if let Some(answer) = store.poll() {
            return answer;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    panic!("the store did not answer");
}

/// Why the store said it is unavailable.
pub fn unavailable(store: &mut HttpStore) -> String {
    match next(store) {
        StoreAnswer::Unavailable(why) => why,
        other => panic!("{other:?}"),
    }
}
