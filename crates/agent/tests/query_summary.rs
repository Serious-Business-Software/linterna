//! Replay-queries contract test 15: one summary line per question, in order, for every kind, with singular nouns
//! for a count of 1 and no suffix for 0.

use agent::{Command, Engine, NoProgress, Registry, Response, entry};
use game::session::Session;
use game::{Inputs, PlayerInput};
use pong::Pong;
use serde_json::{Value, json};

const PONG: &str = include_str!("../../pong/pong.json");

#[test]
fn the_summary_has_a_line_for_each_kind() {
    let mut up = Inputs::default();
    up.players[0] = PlayerInput {
        axis: [0, 1],
        buttons: 0,
    };
    let config: Value = serde_json::from_str(PONG).unwrap();
    let mut s = Session::<Pong>::from_json(config, 1, 60).unwrap();
    for _ in 0..600 {
        s.step(&up);
    }
    let r = s.record();
    let dir = std::env::temp_dir().join(format!("linterna-rq-summary-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("run.json");
    std::fs::write(&path, serde_json::to_string(&r).unwrap()).unwrap();
    let scores: Vec<usize> = (r.events.iter().enumerate())
        .filter(|(_, e)| e.iter().any(|e| e.kind == "score"))
        .map(|(i, _)| i + 1)
        .collect();
    let (first, last, n) = (scores[0], scores[scores.len() - 1], scores.len());
    let opener = r.events[first - 1]
        .iter()
        .find(|e| e.kind == "score")
        .unwrap();
    let (id, value) = (opener.id, opener.value);
    let q = json!([
        {"name": "goals", "events": {"kind": "score"}},
        {"name": "first goal", "events": {"kind": "score", "id": id, "value": value}},
        {"name": "never", "when": "/scores/0 > 99"},
        {"name": "serving", "when": "/dir/0 == 0"},
        {"name": "one", "values": {"pointers": ["/ball"], "at": [5]}},
        {"name": "nothing", "events": {"kind": "no_such_kind"}},
    ]);
    let mut engine = Engine::new(Registry {
        entries: vec![entry::<Pong>(PONG, "Pong")],
    });
    let cmd = Command::Query {
        path,
        questions: q.as_array().unwrap().clone(),
        from: None,
        to: None,
    };
    let Response::Queried {
        results, summary, ..
    } = engine.execute(cmd, &NoProgress).unwrap()
    else {
        panic!("expected Queried");
    };
    let lines: Vec<&str> = summary.lines().collect();
    assert_eq!(lines.len(), 6, "{summary}");
    assert_eq!(
        lines[0],
        format!("goals: {n} events, ticks {first}..{last}")
    );
    let f = results[1].matches[0]["tick"].as_u64().unwrap();
    assert_eq!(lines[1], format!("first goal: 1 event, ticks {f}..{f}"));
    assert_eq!(f as usize, first);
    assert_eq!(lines[2], "never: 0 spans");
    let spans = &results[3].matches;
    let longest = (spans.iter())
        .map(|m| {
            (
                m["ticks"].as_u64().unwrap(),
                m["from"].as_u64().unwrap(),
                m["to"].as_u64().unwrap(),
            )
        })
        .fold(None::<(u64, u64, u64)>, |best, s| match best {
            Some(b) if b.0 >= s.0 => Some(b),
            _ => Some(s),
        })
        .unwrap();
    let noun = if spans.len() == 1 { "span" } else { "spans" };
    let tenths = (longest.0 * 10 + 30) / 60;
    let secs = format!("{}.{}", tenths / 10, tenths % 10);
    let line = format!(
        "serving: {} {noun}, longest {} ticks ({secs} s) at {}..{}",
        spans.len(),
        longest.0,
        longest.1,
        longest.2
    );
    assert_eq!(lines[3], line);
    assert_eq!(lines[4], "one: 1 tick, ticks 5..5");
    assert_eq!(lines[5], "nothing: 0 events");
}
