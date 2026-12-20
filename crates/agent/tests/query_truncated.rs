//! Replay-queries contract test 13: a result lists at most 10,000 matches and its share of the 1 MiB budget, counts
//! every match, replaces values over 4,096 bytes, and its summary covers matches it did not list.

use agent::query::{MATCH_BUDGET, MAX_MATCHES, MAX_VALUE_BYTES};
use agent::{Command, Engine, NoProgress, Registry, Response, entry};
use game::session::Session;
use game::{ConfigError, DrawList, Fx, Game, Inputs, StateHasher, TickCtx, View, WorldPos};
use pong::Pong;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const PONG: &str = include_str!("../../pong/pong.json");

/// Pong (a bot against an idle paddle, never won) for `ticks`, written to a scratch file, with the number of ticks whose value
/// at `pointer` differs from the tick before, counted on a session of its own.
fn replay_file(name: &str, sets: Value, ticks: u32, pointer: &str) -> (PathBuf, u64) {
    let mut config: Value = serde_json::from_str(PONG).unwrap();
    for (k, v) in sets.as_object().unwrap() {
        config[k] = v.clone();
    }
    let mut s = Session::<Pong>::from_json(config, 1, 600).unwrap();
    let mut before = s.state_json().unwrap().pointer(pointer).cloned();
    let mut changes = 0;
    for _ in 0..ticks {
        s.step(&Inputs::default());
        let now = s.state_json().unwrap().pointer(pointer).cloned();
        changes += u64::from(now != before);
        before = now;
    }
    let dir = std::env::temp_dir().join(format!("linterna-rq-trunc-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, serde_json::to_string(&s.record()).unwrap()).unwrap();
    (path, changes)
}

fn query(path: &Path, questions: Vec<Value>) -> Response {
    let engine = Engine::new(Registry {
        entries: vec![entry::<Pong>(PONG, "Pong")],
    });
    let cmd = Command::Query {
        path: path.to_path_buf(),
        questions,
        from: None,
        to: None,
    };
    let mut engine = engine;
    engine.execute(cmd, &NoProgress).unwrap()
}

fn size(v: &Value) -> usize {
    serde_json::to_vec(v).unwrap().len()
}

#[test]
fn more_than_ten_thousand_matches_list_ten_thousand_and_count_them_all() {
    let (path, changes) = replay_file("many.json", json!({"win_score": 1000}), 14_000, "/ball");
    assert!(
        changes > MAX_MATCHES as u64,
        "the ball moves on most ticks: {changes}"
    );
    let Response::Queried {
        results, summary, ..
    } = query(&path, vec![json!({"changed": "/ball"})])
    else {
        panic!("expected Queried");
    };
    let r = &results[0];
    assert_eq!(
        (r.count, r.matches.len(), r.truncated),
        (changes, MAX_MATCHES, true)
    );
    let listed_last = r.matches[MAX_MATCHES - 1]["tick"].as_u64().unwrap();
    let summary_last: u64 = summary.rsplit("..").next().unwrap().parse().unwrap();
    assert!(
        summary_last > listed_last,
        "the summary's last tick covers unlisted matches: {summary}"
    );
}

#[test]
fn each_question_lists_within_its_share_of_the_budget() {
    let (path, _) = replay_file("share.json", json!({"win_score": 1000}), 3_000, "/ball");
    let questions: Vec<Value> = (0..32).map(|_| json!({"changed": "/ball"})).collect();
    let Response::Queried { results, .. } = query(&path, questions) else {
        panic!("expected Queried");
    };
    let share = MATCH_BUDGET / 32;
    for r in &results {
        let used: usize = r.matches.iter().map(size).sum();
        assert!(used <= share, "{used} bytes over the share of {share}");
        assert!(
            used + 200 > share,
            "the list stops only when the next match would not fit: {used}"
        );
        assert!(r.truncated && r.count > r.matches.len() as u64);
    }
    assert_eq!(results[0].matches, results[31].matches);
}

/// A game whose list grows by one seven-digit number a tick, so its JSON passes 4,096 bytes after about 512 ticks.
struct Growing;

#[derive(Clone, serde::Serialize)]
struct Grown {
    list: Vec<u32>,
}

impl Game for Growing {
    type Config = u32;
    type State = Grown;
    const NAME: &'static str = "growing";
    const TICK_RATE: u32 = 60;

    fn init(_: &u32, _: u32) -> Result<Grown, ConfigError> {
        Ok(Grown { list: Vec::new() })
    }

    fn tick(state: &mut Grown, _: &Inputs, ctx: &mut TickCtx) {
        state.list.push(1_000_000 + ctx.tick());
    }

    fn hash(state: &Grown, h: &mut StateHasher) {
        state.list.iter().for_each(|v| h.write_u32(*v));
    }

    fn draw(_: &Grown, _: &mut DrawList) {}

    fn view(_: &Grown) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
}

#[test]
fn a_value_over_four_kilobytes_is_replaced_by_its_size() {
    let mut s = Session::<Growing>::from_json(json!(0), 1, 600).unwrap();
    for _ in 0..700 {
        s.step(&Inputs::default());
    }
    let dir = std::env::temp_dir().join(format!("linterna-rq-trunc-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("growing.json");
    std::fs::write(&path, serde_json::to_string(&s.record()).unwrap()).unwrap();
    let mut engine = Engine::new(Registry {
        entries: vec![entry::<Growing>("0", "grows")],
    });
    let cmd = Command::Query {
        path,
        questions: vec![json!({"changed": "/list"})],
        from: Some(480),
        to: Some(560),
    };
    let Response::Queried { results, .. } = engine.execute(cmd, &NoProgress).unwrap() else {
        panic!("expected Queried");
    };
    let r = &results[0];
    assert_eq!((r.count, r.matches.len(), r.truncated), (81, 81, false));
    let mut replaced = 0;
    for m in &r.matches {
        let t = m["tick"].as_u64().unwrap() as usize;
        let full = size(&json!(
            (0..t).map(|i| 1_000_000 + i as u32).collect::<Vec<u32>>()
        ));
        if full > MAX_VALUE_BYTES {
            assert_eq!(
                m["after"],
                json!(format!("too large ({full} bytes)")),
                "tick {t}"
            );
            replaced += 1;
        } else {
            assert_eq!(m["after"].as_array().map(Vec::len), Some(t), "tick {t}");
        }
    }
    assert!(replaced > 20 && replaced < 81, "{replaced} values replaced");
}
