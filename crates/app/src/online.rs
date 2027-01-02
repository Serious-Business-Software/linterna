//! `linterna online` and `linterna netplay-server`: rollback netplay through a relay (native only). The window is
//! [`crate::online_window`]; this module holds the headless runner agents and tests use, and the development server command.

use crate::cli::{NetplayServerArgs, OnlineArgs};
use anyhow::{Context, Result, bail};
use game::Game;
use netplay::InputScript;
use netplay::online::{OnlineMatch, OnlineOptions, OnlinePhase};
use netplay::start::DelayPolicy;
use netplay_native::{DevServer, UrlLobby};
use std::io::Write;
use std::time::{Duration, Instant};

/// How long a headless match may take before it gives up.
pub const HEADLESS_DEADLINE: Duration = Duration::from_secs(120);
/// How long a finished headless peer keeps sending so the other side receives its last inputs.
pub const END_GRACE: Duration = Duration::from_secs(2);

/// Runs `linterna netplay-server`: prints `{"listening": "ws://..."}` and serves until killed.
pub fn serve(args: &NetplayServerArgs) -> Result<()> {
    let server = DevServer::bind((args.bind.as_str(), args.port))
        .with_context(|| format!("cannot listen on {}:{}", args.bind, args.port))?;
    let addr = server.local_addr()?;
    println!(
        "{}",
        serde_json::json!({ "listening": format!("ws://{addr}") })
    );
    std::io::stdout().flush()?;
    server.run();
    Ok(())
}

/// Runs `linterna online`. Only the engine's Pong plays online for now.
pub fn run(args: &OnlineArgs) -> Result<()> {
    match args.game.as_str() {
        #[cfg(feature = "fixtures")]
        "pong" => play::<pong::Pong>(
            args,
            serde_json::to_value(pong::PongConfig::default())?,
            || crate::registry::pong_audio_player(audio::open_default_backend()),
        ),
        other => bail!("{other} does not play online in this build (try: pong)"),
    }
}

/// Unpredictable 64-bit values from the operating system's randomness, for the match id and the host's seed.
pub fn random_source() -> Box<dyn FnMut() -> u64> {
    Box::new(|| getrandom::u64().expect("the operating system's random source failed"))
}

/// Connects as host or joiner per `args`.
pub fn connect<G: Game>(args: &OnlineArgs, config: serde_json::Value) -> Result<OnlineMatch<G>> {
    let mut random = random_source();
    let seed = args.seed.unwrap_or_else(|| random() as u32);
    let opts = OnlineOptions {
        name: args.name.clone(),
        config,
        seed,
        delay: DelayPolicy::Auto,
        random,
    };
    let mut lobby = UrlLobby::new(&args.relay);
    let m = match &args.join {
        Some(code) => OnlineMatch::join(&mut lobby, code, opts),
        None => OnlineMatch::host(&mut lobby, opts),
    };
    m.map_err(anyhow::Error::msg)
}

fn play<G: Game>(
    args: &OnlineArgs,
    config: serde_json::Value,
    make_audio: impl FnOnce() -> Result<crate::online_window::OnlineAudioPlayer>,
) -> Result<()> {
    if args.headless {
        return headless::<G>(args, config);
    }
    // Connect first, so a bad code or an unreachable relay fails before any window opens.
    let m = connect::<G>(args, config)?;
    let audio = match make_audio() {
        Ok(audio) => Some(audio),
        Err(err) => {
            eprintln!("sound is off: {err:#}");
            None
        }
    };
    crate::online_window::run_window_with_audio(m, audio)
}

/// The headless runner: scripted inputs for this member's slot, a JSON line with the code once the host waits, and
/// one with the confirmed hash after `--ticks` ticks.
fn headless<G: Game>(args: &OnlineArgs, config: serde_json::Value) -> Result<()> {
    let mut m = connect::<G>(args, config)?;
    let script = InputScript::new(args.script);
    let started = Instant::now();
    let mut last = started;
    let mut code_shown = false;
    let mut finished: Option<Instant> = None;
    loop {
        if started.elapsed() > HEADLESS_DEADLINE {
            bail!(
                "no confirmed tick {} within {HEADLESS_DEADLINE:?}",
                args.ticks
            );
        }
        std::thread::sleep(Duration::from_millis(2));
        let now = Instant::now();
        let elapsed = u64::try_from((now - last).as_nanos()).unwrap_or(u64::MAX);
        last = now;
        let slot = m.owned_mask().trailing_zeros() as usize;
        let mut tick = m.ticks().map_or(0, |(t, _)| t);
        let now_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        m.frame(now_ms, elapsed, &mut |_: &G::State| {
            tick += 1;
            vec![script.at(tick - 1, slot)]
        });
        m.take_confirmed_events();
        match m.phase().clone() {
            OnlinePhase::Waiting { code } if !code_shown && args.join.is_none() => {
                code_shown = true;
                println!("{}", serde_json::json!({ "code": code }));
                std::io::stdout().flush()?;
            }
            OnlinePhase::Ended(why) if finished.is_none() => {
                write_desync(&m, args)?;
                bail!("the match ended before tick {}: {why}", args.ticks);
            }
            _ => {}
        }
        let confirmed = m
            .ticks()
            .and_then(|(_, c)| c)
            .is_some_and(|c| c >= args.ticks);
        if confirmed && finished.is_none() {
            finished = Some(Instant::now());
        }
        if let Some(at) = finished
            && (others_have(&m, args.ticks)
                || at.elapsed() > END_GRACE
                || matches!(m.phase(), OnlinePhase::Ended(_)))
        {
            break;
        }
    }
    let hash = m.confirmed_hash(args.ticks).context("no confirmed hash")?;
    if let Some(path) = &args.record {
        let record = m.record().context("no confirmed record")?;
        std::fs::write(path, serde_json::to_vec(&record)?)
            .with_context(|| format!("cannot write {}", path.display()))?;
    }
    m.leave();
    println!(
        "{}",
        serde_json::json!({ "tick": args.ticks, "hash": hash.to_hex() })
    );
    Ok(())
}

/// Every other player has acknowledged this member's slots through `tick` (or has left).
fn others_have<G: Game>(m: &OnlineMatch<G>, tick: u32) -> bool {
    m.status().is_some_and(|s| {
        s.links
            .values()
            .filter(|l| l.connected)
            .all(|l| l.acked_tick.is_some_and(|a| a >= tick))
    })
}

fn write_desync<G: Game>(m: &OnlineMatch<G>, args: &OnlineArgs) -> Result<()> {
    let Some(report) = m.desync_report() else {
        return Ok(());
    };
    let dir = args
        .record
        .as_deref()
        .and_then(std::path::Path::parent)
        .unwrap_or(std::path::Path::new("."));
    let path = dir.join("desync.json");
    std::fs::write(&path, serde_json::to_vec_pretty(report)?)
        .with_context(|| format!("cannot write {}", path.display()))?;
    eprintln!("wrote {}", path.display());
    Ok(())
}
