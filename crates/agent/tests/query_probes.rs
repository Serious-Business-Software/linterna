//! Replay-queries contract test 7, RQ-4b part, through the `query` command: probes arrive at the state tick the step
//! that made them led to, with their values; a kindless question lists every kind; only asked probes run their
//! closures; each probes result has `dropped` and its summary line. It also holds contract test 8 (the probe limits).

use agent::query::{MAX_MATCHES, QueryResult};
use agent::{Command, Engine, NoProgress, Registry, Response, entry};
use game::probe::MAX_PROBES_PER_TICK;
use game::session::Session;
use game::{ConfigError, DrawList, Fx, Game, Inputs, StateHasher, TickCtx, View, WorldPos};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::cell::Cell;
use std::path::{Path, PathBuf};

/// Each call gets its own directory: tests in this file run in parallel in one process.
fn next_dir() -> u32 {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

thread_local! {
    static CALLS: Cell<[u64; 4]> = const { Cell::new([0; 4]) };
}

fn called(kind: usize) {
    CALLS.with(|c| {
        let mut n = c.get();
        n[kind] += 1;
        c.set(n);
    });
}

/// How many probe closures of each kind (`a.step`, `b.look`, `c.burst`, `d.big`) this thread has run.
fn calls() -> [u64; 4] {
    CALLS.with(Cell::get)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
struct ProberConfig {
    /// `c.burst` probes per tick.
    pub burst: u32,
    /// Whether to probe `d.big`, a value over 4,096 bytes.
    pub big: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
struct ProberState {
    x: i32,
    ticks: u32,
    burst: u32,
    big: bool,
}

/// Probes `a.step` (id 0, its `x` and `TickCtx::tick`), `b.look` (id `tick % 2`) and, when configured, `c.burst` and
/// `d.big` every tick.
struct Prober;

impl Game for Prober {
    type Config = ProberConfig;
    type State = ProberState;
    const NAME: &'static str = "prober";
    const TICK_RATE: u32 = 60;

    fn init(c: &ProberConfig, _: u32) -> Result<ProberState, ConfigError> {
        let (burst, big) = (c.burst, c.big);
        Ok(ProberState {
            burst,
            big,
            ..ProberState::default()
        })
    }

    fn tick(state: &mut ProberState, inputs: &Inputs, ctx: &mut TickCtx) {
        state.x += i32::from(inputs.players[0].axis[0]) + 1;
        let (x, t) = (state.x, ctx.tick());
        ctx.probe("a.step", 0, || {
            called(0);
            json!({"x": x, "tick": t})
        });
        ctx.probe("b.look", t % 2, || {
            called(1);
            json!(t)
        });
        for i in 0..state.burst {
            ctx.probe("c.burst", i, || {
                called(2);
                json!(i)
            });
        }
        if state.big {
            ctx.probe("d.big", 0, || {
                called(3);
                json!("x".repeat(5000))
            });
        }
        state.ticks += 1;
    }

    fn hash(state: &ProberState, h: &mut StateHasher) {
        h.write_i32(state.x);
        h.write_u32(state.ticks);
    }

    fn draw(_: &ProberState, _: &mut DrawList) {}

    fn view(_: &ProberState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(10),
        }
    }
}

/// A `Prober` replay of `ticks` idle ticks, recorded with plain steps, written to a scratch file.
fn prober_replay(name: &str, config: Value, ticks: u32) -> PathBuf {
    let mut s = Session::<Prober>::from_json(config, 1, 600).unwrap();
    for _ in 0..ticks {
        s.step(&Inputs::default());
    }
    let dir = std::env::temp_dir().join(format!(
        "linterna-rq-probes-{}-{}",
        std::process::id(),
        next_dir()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, serde_json::to_string(&s.record()).unwrap()).unwrap();
    path
}

/// Runs `questions` on the `Prober` replay at `path` over `from..=to`, with the summary.
fn probe_query(
    path: &Path,
    questions: Value,
    from: Option<u32>,
    to: Option<u32>,
) -> (Vec<QueryResult>, String) {
    let mut engine = Engine::new(Registry {
        entries: vec![entry::<Prober>(r#"{"burst": 0, "big": false}"#, "Prober")],
    });
    let cmd = Command::Query {
        path: path.to_path_buf(),
        questions: questions.as_array().unwrap().clone(),
        from,
        to,
    };
    match engine.execute(cmd, &NoProgress).unwrap() {
        Response::Queried {
            results, summary, ..
        } => (results, summary),
        other => panic!("expected Queried, got {other:?}"),
    }
}

#[test]
fn probes_arrive_at_the_tick_their_step_led_to() {
    let path = prober_replay("ticks.json", json!({"burst": 0, "big": false}), 20);
    let q = json!([{"name": "steps", "probes": {"kind": "a.step"}}]);
    let (results, summary) = probe_query(&path, q, None, None);
    let r = &results[0];
    assert_eq!(
        (r.kind.as_str(), r.count, r.dropped),
        ("probes", 20, Some(0))
    );
    for (i, m) in r.matches.iter().enumerate() {
        let t = i as u64 + 1;
        let want = json!({"tick": t, "kind": "a.step", "id": 0, "value": {"x": t, "tick": t - 1}});
        assert_eq!(
            *m, want,
            "a probe made stepping to tick {t} is reported at {t}"
        );
    }
    assert_eq!(summary, "steps: 20 probes, ticks 1..20");
}

#[test]
fn a_kindless_question_lists_every_kind_and_an_id_filters() {
    let path = prober_replay("kinds.json", json!({"burst": 0, "big": false}), 6);
    let q = json!([{"probes": {}}, {"probes": {"kind": "b.look", "id": 1}}, {"changed": "/x"}]);
    let (results, summary) = probe_query(&path, q, None, None);
    let kinds: Vec<(u64, &str)> = (results[0].matches.iter())
        .map(|m| (m["tick"].as_u64().unwrap(), m["kind"].as_str().unwrap()))
        .collect();
    let want: Vec<(u64, &str)> = (1..=6)
        .flat_map(|t| [(t, "a.step"), (t, "b.look")])
        .collect();
    assert_eq!(kinds, want);
    let ticks: Vec<u64> = (results[1].matches.iter())
        .map(|m| m["tick"].as_u64().unwrap())
        .collect();
    assert_eq!(
        ticks,
        vec![2, 4, 6],
        "b.look has id 1 on odd inner ticks, which lead to even state ticks"
    );
    assert_eq!(results[2].dropped, None, "only probes results have dropped");
    assert_eq!(summary.lines().nth(1), Some("q1: 3 probes, ticks 2..6"));
}

#[test]
fn only_asked_probes_run_their_closures() {
    let path = prober_replay("asked.json", json!({"burst": 3, "big": false}), 40);
    let before = calls();
    let q = json!([{"probes": {"kind": "b.look", "id": 1}}, {"changed": "/x"}]);
    let (results, _) = probe_query(&path, q, None, None);
    let after = calls();
    assert_eq!(results[0].count, 20);
    let ran: Vec<u64> = (0..4).map(|k| after[k] - before[k]).collect();
    assert_eq!(
        ran,
        vec![0, 20, 0, 0],
        "a query without a probes question about a kind never runs its closures"
    );
}

// Replay-queries contract test 8: a probes question keeps at most 1,024 probes per tick and counts the rest in
// `dropped`, a busy kind does not crowd out another, a value over 4,096 bytes is replaced, a full list stops running
// closures, and no probe outside `from..=to` is reported or run.

#[test]
fn a_tick_keeps_its_first_probes_and_counts_the_rest_as_dropped() {
    let burst = MAX_PROBES_PER_TICK as u64 + 6;
    let path = prober_replay("cap.json", json!({"burst": burst, "big": false}), 3);
    let q = json!([{"probes": {"kind": "c.burst"}}, {"probes": {"kind": "a.step"}}]);
    let (results, _) = probe_query(&path, q, None, None);
    let cap = MAX_PROBES_PER_TICK as u64;
    assert_eq!((results[0].count, results[0].dropped), (3 * cap, Some(18)));
    assert_eq!(results[0].matches.len() as u64, 3 * cap);
    let first: Vec<u64> = (results[0].matches.iter().take(cap as usize))
        .map(|m| m["id"].as_u64().unwrap())
        .collect();
    assert_eq!(first, (0..cap).collect::<Vec<_>>());
    assert_eq!(
        (results[1].count, results[1].dropped),
        (3, Some(0)),
        "a busy kind does not crowd out another"
    );
}

#[test]
fn a_large_probe_value_is_replaced_by_its_size() {
    let path = prober_replay("big.json", json!({"burst": 0, "big": true}), 2);
    let (results, _) = probe_query(&path, json!([{"probes": {"kind": "d.big"}}]), None, None);
    let n = serde_json::to_vec(&json!("x".repeat(5000))).unwrap().len();
    assert_eq!(
        results[0].matches[0]["value"],
        json!(format!("too large ({n} bytes)"))
    );
}

#[test]
fn a_full_list_stops_running_closures() {
    let path = prober_replay("full.json", json!({"burst": 1000, "big": false}), 12);
    let before = calls();
    let (results, _) = probe_query(&path, json!([{"probes": {"kind": "c.burst"}}]), None, None);
    let ran = calls()[2] - before[2];
    let r = &results[0];
    assert_eq!(
        (r.count, r.matches.len(), r.truncated),
        (12_000, MAX_MATCHES, true)
    );
    assert_eq!(
        ran, MAX_MATCHES as u64,
        "the list filled after tick 10, so ticks 11 and 12 ran none"
    );
}

#[test]
fn no_probe_outside_from_and_to_is_reported_or_run() {
    let path = prober_replay("range.json", json!({"burst": 0, "big": false}), 30);
    let before = calls();
    let (results, _) = probe_query(
        &path,
        json!([{"probes": {"kind": "a.step"}}]),
        Some(5),
        Some(8),
    );
    let ticks: Vec<u64> = (results[0].matches.iter())
        .map(|m| m["tick"].as_u64().unwrap())
        .collect();
    assert_eq!(ticks, vec![5, 6, 7, 8]);
    assert_eq!(
        calls()[0] - before[0],
        4,
        "steps before from run no closures"
    );
}
