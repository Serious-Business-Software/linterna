//! Review round 2 (ML-11a): every part of a run is bounded while it is read, and a link or file is only written
//! when its reader would take it back. A config (with the launch context) is capped at `MAX_CONFIG_BYTES` of JSON
//! before it is parsed, and a run's `[count, input]` entries stop as soon as their ticks pass `MAX_RUN_TICKS`.

use fixed::StateHash;
use game::Inputs;
use game::moment::{
    MAX_CONFIG_BYTES, MAX_RUN_TICKS, MomentError, MomentLink, MomentRun, MomentSource, ReplayStore,
    link,
};
use serde_json::json;

fn run(config: serde_json::Value, ticks: usize) -> MomentRun {
    MomentRun {
        game: "pong".into(),
        config,
        seed: 1,
        launch: None,
        inputs: vec![Inputs::default(); ticks],
    }
}

fn big_config() -> serde_json::Value {
    json!({ "pad": vec![0; MAX_CONFIG_BYTES] })
}

#[derive(Default)]
struct Kept(Vec<(String, usize)>);

impl ReplayStore for Kept {
    fn locate(&self, reference: &str) -> Result<String, MomentError> {
        Ok(reference.to_string())
    }
    fn keep(&mut self, reference: &str, json: &str) -> Result<(), MomentError> {
        self.0.push((reference.to_string(), json.len()));
        Ok(())
    }
}

#[test]
fn a_config_over_the_cap_is_refused_before_it_is_parsed() {
    let text = run(big_config(), 3).to_json();
    assert!(text.len() < 4 * MAX_CONFIG_BYTES);
    assert!(matches!(
        MomentRun::from_json(&text),
        Err(MomentError::TooLarge { what: "config", .. })
    ));
    let replay = json!({
        "version": 1, "game": "pong", "config": big_config(), "seed": 1,
        "inputs": [], "hashes": [], "events": [],
    });
    assert!(matches!(
        MomentRun::from_json(&replay.to_string()),
        Err(MomentError::TooLarge { what: "config", .. })
    ));
}

#[test]
fn input_entries_stop_at_the_tick_limit_while_read() {
    let entries = vec![json!([1, {"players": [{}]}]); MAX_RUN_TICKS as usize + 1];
    let text = json!({"game": "pong", "config": {}, "seed": 1, "inputs": entries}).to_string();
    assert!(matches!(
        MomentRun::from_json(&text),
        Err(MomentError::TooLarge { what: "run", .. })
    ));
    let zero = json!({"game": "pong", "config": {}, "seed": 1, "inputs": [[0, {"players": [{}]}]]});
    assert!(matches!(
        MomentRun::from_json(&zero.to_string()),
        Err(MomentError::Malformed(_))
    ));
}

#[test]
fn a_run_with_a_config_over_the_cap_is_never_written() {
    let big = run(big_config(), 3);
    let end = StateHash::default();
    let inline = MomentLink {
        tick: 1,
        end,
        source: MomentSource::Run(big.clone()),
    };
    assert!(matches!(
        inline.to_fragment(),
        Err(MomentError::TooLarge { what: "config", .. })
    ));
    let mut store = Kept::default();
    assert!(matches!(
        link(&big, 1, end, &mut store),
        Err(MomentError::TooLarge { what: "config", .. })
    ));
    assert!(store.0.is_empty());
}

#[test]
fn every_written_link_and_file_reads_back() {
    let mut seed = 5u64;
    let mut inputs = Vec::new();
    for _ in 0..MAX_RUN_TICKS {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let mut input = Inputs::default();
        input.players[0].buttons = (seed >> 48) as u16;
        inputs.push(input);
    }
    let long = MomentRun {
        inputs,
        ..run(json!({}), 0)
    };
    let mut store = Kept::default();
    match link(&long, 7, StateHash::default(), &mut store) {
        Ok(fragment) => {
            let parsed = MomentLink::parse(&fragment).unwrap();
            assert!(matches!(parsed.source, MomentSource::File(_)));
            assert!(store.0[0].1 <= game::moment::MAX_FILE_BYTES);
        }
        Err(e) => {
            assert!(matches!(
                e,
                MomentError::TooLarge {
                    what: "replay file",
                    ..
                }
            ));
            assert!(store.0.is_empty());
        }
    }
}
