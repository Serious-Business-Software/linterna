//! Checks a relay deployment end to end: two Pong members in this process create and join a room through `<url>`
//! (`ws://` or `wss://`), play 240 ticks with rollback netplay and must agree on the confirmed state hash.
//!
//! `cargo run -p netplay_native --example relay_check -- wss://relay.example.workers.dev`
//!
//! `local` instead of a URL starts the development server in this process first. Prints one JSON line and exits 0
//! when every check passes, 1 otherwise.

#![forbid(unsafe_code)]

use game::replay::verify;
use netplay::InputScript;
use netplay::online::{OnlineMatch, OnlineOptions, OnlinePhase};
use netplay::start::DelayPolicy;
use netplay_native::{DevServer, UrlLobby};
use pong::{Pong, PongConfig};
use std::time::{Duration, Instant};

const TICKS: u32 = 240;
const DEADLINE: Duration = Duration::from_secs(60);

fn options(name: &str, salt: u64) -> OnlineOptions {
    let mut s = salt ^ std::hash::BuildHasher::hash_one(&std::hash::RandomState::new(), name);
    OnlineOptions {
        name: name.into(),
        config: serde_json::to_value(PongConfig::default()).expect("pong config serializes"),
        seed: 1,
        delay: DelayPolicy::Auto,
        random: Box::new(move || {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            s
        }),
    }
}

fn run(url: &str) -> Result<serde_json::Value, String> {
    let script = InputScript::new(0x0F_00CC);
    let started = Instant::now();
    let mut host = OnlineMatch::<Pong>::host(&mut UrlLobby::new(url), options("Host", 1))?;
    let mut guest: Option<OnlineMatch<Pong>> = None;
    let mut code = String::new();
    let mut last = Instant::now();
    loop {
        if started.elapsed() > DEADLINE {
            return Err(format!("no agreement on tick {TICKS} within {DEADLINE:?}"));
        }
        std::thread::sleep(Duration::from_millis(4));
        let now = Instant::now();
        let (now_ms, elapsed) = (started.elapsed().as_millis() as u64, now - last);
        last = now;
        if guest.is_none()
            && let OnlinePhase::Waiting { code: c } = host.phase()
        {
            code = c.clone();
            guest = Some(OnlineMatch::join(
                &mut UrlLobby::new(url),
                c,
                options("Guest", 2),
            )?);
        }
        for (slot, m) in std::iter::once(&mut host)
            .chain(guest.iter_mut())
            .enumerate()
        {
            let mut tick = m.ticks().map_or(0, |(t, _)| t);
            m.frame(now_ms, elapsed.as_nanos() as u64, &mut |_: &_| {
                tick += 1;
                vec![script.at(tick - 1, slot)]
            });
            if let OnlinePhase::Ended(why) = m.phase() {
                return Err(format!("member {slot} ended: {why}"));
            }
        }
        let done = |m: &OnlineMatch<Pong>| m.ticks().is_some_and(|(_, c)| c >= Some(TICKS));
        if done(&host) && guest.as_ref().is_some_and(done) {
            break;
        }
    }
    let guest = guest.ok_or("no guest")?;
    let (h, g) = (host.confirmed_hash(TICKS), guest.confirmed_hash(TICKS));
    if h.is_none() || h != g {
        return Err(format!("hashes differ at tick {TICKS}: {h:?} / {g:?}"));
    }
    for m in [&host, &guest] {
        let record = m.record().ok_or("no record")?;
        if let Some(diff) = verify::<Pong>(&record).map_err(|e| e.to_string())? {
            return Err(format!("a record does not verify: {diff:?}"));
        }
    }
    let rtt = guest
        .status()
        .and_then(|s| s.links.values().next().and_then(|l| l.rtt_ms));
    Ok(serde_json::json!({
        "ok": true,
        "code": code,
        "ticks": TICKS,
        "seconds": started.elapsed().as_secs_f32(),
        "rtt_ms": rtt,
    }))
}

fn main() {
    let Some(url) = std::env::args().nth(1) else {
        eprintln!("usage: relay_check <ws://... or wss://...>");
        std::process::exit(2);
    };
    let url = if url == "local" {
        let server = DevServer::bind("127.0.0.1:0").and_then(DevServer::spawn);
        format!("ws://{}", server.expect("bind a local development server"))
    } else {
        url
    };
    match run(&url) {
        Ok(report) => println!("{report}"),
        Err(why) => {
            println!("{}", serde_json::json!({ "ok": false, "error": why }));
            std::process::exit(1);
        }
    }
}
