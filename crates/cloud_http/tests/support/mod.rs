//! A small server speaking the cloud saves protocol, in memory, on a local port: enough to test the client against.

#![allow(dead_code)]

pub mod hiker;

use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

pub const TOKEN: &str = "good-token";

#[derive(Clone)]
struct Stored {
    version: String,
    hash: String,
    saved_at: u64,
    tick: u32,
    tombstone: bool,
    bytes: Vec<u8>,
}

#[derive(Default)]
pub struct State {
    saves: BTreeMap<(String, String), Stored>,
    next: u64,
    pub max_bytes: Option<u64>,
    pub max_slots: Option<u32>,
    /// Answer every request with this status instead, such as 503.
    pub fail_with: Option<u16>,
    pub requests: Vec<String>,
    /// The link code last shown, and the devices made and revoked.
    pub code: Option<String>,
    pub devices: u32,
    pub revoked: Vec<String>,
}

pub struct FakeServer {
    pub url: String,
    pub state: Arc<Mutex<State>>,
}

impl FakeServer {
    pub fn start(max_bytes: Option<u64>, max_slots: Option<u32>) -> FakeServer {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let state = Arc::new(Mutex::new(State {
            max_bytes,
            max_slots,
            ..State::default()
        }));
        let shared = state.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let state = shared.clone();
                std::thread::spawn(move || serve(stream, &state));
            }
        });
        FakeServer { url, state }
    }
}

struct Request {
    method: String,
    path: String,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
}

fn serve(stream: TcpStream, state: &Mutex<State>) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut out = stream;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            return;
        }
        let mut parts = line.split_whitespace();
        let (method, path) = (
            parts.next().unwrap_or("").to_owned(),
            parts.next().unwrap_or("").to_owned(),
        );
        let mut headers = BTreeMap::new();
        loop {
            let mut h = String::new();
            reader.read_line(&mut h).unwrap();
            let h = h.trim_end();
            if h.is_empty() {
                break;
            }
            let (name, value) = h.split_once(':').unwrap();
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
        }
        let len: usize = headers
            .get("content-length")
            .map_or(0, |v| v.parse().unwrap());
        let mut body = vec![0; len];
        reader.read_exact(&mut body).unwrap();
        let (status, extra, reply) = handle(
            &Request {
                method,
                path,
                headers,
                body,
            },
            &mut state.lock().unwrap(),
        );
        let mut head = format!("HTTP/1.1 {status} X\r\nContent-Length: {}\r\n", reply.len());
        for (name, value) in extra {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str("\r\n");
        if out
            .write_all(head.as_bytes())
            .and_then(|()| out.write_all(&reply))
            .is_err()
        {
            return;
        }
    }
}

fn wire(slot: &str, s: &Stored) -> Value {
    json!({"slot": slot, "version": s.version, "content_hash": s.hash, "saved_at_ms": s.saved_at,
        "tick": s.tick, "size": s.bytes.len(), "tombstone": s.tombstone})
}

fn reply(status: u16, body: Value) -> (u16, Vec<(String, String)>, Vec<u8>) {
    (
        status,
        vec![("Content-Type".into(), "application/json".into())],
        body.to_string().into_bytes(),
    )
}

fn handle(req: &Request, st: &mut State) -> (u16, Vec<(String, String)>, Vec<u8>) {
    st.requests.push(format!("{} {}", req.method, req.path));
    if let Some(status) = st.fail_with {
        return reply(status, json!({"error": "down"}));
    }
    let device = |st: &mut State| {
        st.devices += 1;
        reply(
            200,
            json!({"player": "p1", "device": format!("d{}", st.devices), "token": TOKEN}),
        )
    };
    match (req.method.as_str(), req.path.as_str()) {
        ("POST", "/v1/players") => return device(st),
        ("POST", "/v1/devices") => {
            let body: Value = serde_json::from_slice(&req.body).unwrap_or_default();
            if st.code.is_some() && body["code"].as_str() == st.code.as_deref() {
                st.code = None;
                return device(st);
            }
            return reply(401, json!({"error": "bad_code"}));
        }
        _ => {}
    }
    if req.headers.get("authorization").map(String::as_str) != Some(&format!("Bearer {TOKEN}")) {
        return reply(401, json!({"error": "unauthorized"}));
    }
    let parts: Vec<&str> = req.path.trim_start_matches('/').split('/').collect();
    match (req.method.as_str(), parts.as_slice()) {
        ("POST", ["v1", "link-codes"]) => {
            st.code = Some("KQ7-29F".into());
            reply(200, json!({"code": "KQ7-29F", "expires_at_ms": 600_000}))
        }
        ("DELETE", ["v1", "devices", id]) => {
            st.revoked.push(id.to_string());
            (204, vec![], vec![])
        }
        ("GET", ["v1", "limits"]) => reply(
            200,
            json!({"max_bytes": st.max_bytes, "max_slots": st.max_slots}),
        ),
        ("GET", ["v1", "games", game, "saves"]) => {
            let saves: Vec<Value> = st
                .saves
                .iter()
                .filter(|((g, _), _)| g == game)
                .map(|((_, slot), s)| wire(slot, s))
                .collect();
            reply(200, json!({"saves": saves}))
        }
        (method, ["v1", "games", game, "saves", slot]) => {
            let key = (game.to_string(), slot.to_string());
            let current = st.saves.get(&key).cloned();
            let conflict = |c: &Option<Stored>| {
                reply(
                    409,
                    json!({"error": "conflict", "current": c.as_ref().map(|s| wire(slot, s))}),
                )
            };
            match method {
                "GET" => match current {
                    None => reply(404, json!({"error": "not_found"})),
                    Some(s) => {
                        let headers = vec![
                            ("ETag".into(), format!("\"{}\"", s.version)),
                            ("X-Content-Hash".into(), s.hash.clone()),
                            ("X-Saved-At".into(), s.saved_at.to_string()),
                            ("X-Tick".into(), s.tick.to_string()),
                            (
                                "X-Tombstone".into(),
                                if s.tombstone { "1" } else { "0" }.into(),
                            ),
                        ];
                        (200, headers, s.bytes)
                    }
                },
                "PUT" => {
                    if let Some(max) = st.max_bytes.filter(|&m| req.body.len() as u64 > m) {
                        return reply(413, json!({"error": "too_large", "max_bytes": max}));
                    }
                    let ok = match (
                        req.headers.get("if-none-match"),
                        req.headers.get("if-match"),
                    ) {
                        (Some(star), None) if star == "*" => current.is_none(),
                        (None, Some(tag)) => current
                            .as_ref()
                            .is_some_and(|c| *tag == format!("\"{}\"", c.version)),
                        _ => return reply(428, json!({"error": "precondition_required"})),
                    };
                    if !ok {
                        return conflict(&current);
                    }
                    let tombstone = req.headers.get("x-tombstone").is_some_and(|v| v == "1");
                    let live = st
                        .saves
                        .iter()
                        .filter(|((g, _), s)| g == game && !s.tombstone)
                        .count() as u32;
                    let adds = !tombstone && current.as_ref().is_none_or(|c| c.tombstone);
                    if adds && st.max_slots.is_some_and(|m| live >= m) {
                        return reply(409, json!({"error": "slot_limit"}));
                    }
                    st.next += 1;
                    let stored = Stored {
                        version: format!("v{}", st.next),
                        hash: req.headers["x-content-hash"].clone(),
                        saved_at: req.headers["x-saved-at"].parse().unwrap(),
                        tick: req.headers["x-tick"].parse().unwrap(),
                        tombstone,
                        bytes: req.body.clone(),
                    };
                    let body = wire(slot, &stored);
                    st.saves.insert(key, stored);
                    reply(200, body)
                }
                "DELETE" => match current {
                    None => reply(404, json!({"error": "not_found"})),
                    Some(c)
                        if req.headers.get("if-match") != Some(&format!("\"{}\"", c.version)) =>
                    {
                        conflict(&Some(c))
                    }
                    Some(c) if !c.tombstone => reply(409, json!({"error": "live_save"})),
                    Some(_) => {
                        st.saves.remove(&key);
                        (204, vec![], vec![])
                    }
                },
                _ => reply(405, json!({"error": "method"})),
            }
        }
        _ => reply(404, json!({"error": "not_found"})),
    }
}
