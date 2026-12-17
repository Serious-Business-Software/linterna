//! Review round 1 (ML-10b): a full replay file opened as a moment run reads only what re-simulation needs. Its
//! per-tick hashes, events and event positions are skipped unread, and its inputs stop at `MAX_RUN_TICKS` while
//! they are read, so a large file never builds those arrays in memory.

use game::Inputs;
use game::moment::{MAX_RUN_TICKS, MomentError, MomentRun};
use serde_json::json;

fn replay(ticks: usize, hashes: serde_json::Value) -> String {
    json!({
        "version": 1,
        "game": "pong",
        "config": {"speed": 3},
        "seed": 7,
        "inputs": vec![json!({"players": [{}]}); ticks],
        "hashes": hashes,
        "events": vec![Vec::<()>::new(); ticks],
    })
    .to_string()
}

#[test]
fn a_full_replay_is_read_without_its_hashes_or_events() {
    let text = replay(3, json!([{"not": "a hash"}, 1, [2, 3]]));
    let run = MomentRun::from_json(&text).unwrap();
    assert_eq!(run.game, "pong");
    assert_eq!(run.seed, 7);
    assert_eq!(run.inputs, vec![Inputs::default(); 3]);
}

#[test]
fn a_full_replay_longer_than_the_limit_is_refused_as_too_large() {
    let text = replay(MAX_RUN_TICKS as usize + 1, json!([]));
    assert!(matches!(
        MomentRun::from_json(&text),
        Err(MomentError::TooLarge { what: "run", .. })
    ));
}

#[test]
fn a_full_replay_of_an_unknown_version_is_still_malformed() {
    let text = replay(2, json!([])).replace("\"version\":1", "\"version\":9");
    assert!(matches!(
        MomentRun::from_json(&text),
        Err(MomentError::Malformed(_))
    ));
}
