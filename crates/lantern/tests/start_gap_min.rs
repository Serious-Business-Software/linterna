//! Review R4g: a start gap of 0 could put a wanderer on the player's start cell, so `start_gap` must be at least 1,
//! and the goals file tunes it from 1. The default (6) is unchanged.

use game::Game;
use lantern::{Lantern, LanternConfig};

fn config(extra: serde_json::Value) -> LanternConfig {
    serde_json::from_value(extra).unwrap()
}

#[test]
fn a_gap_of_zero_is_refused_naming_it() {
    let e = Lantern::init(&config(serde_json::json!({ "start_gap": 0 })), 1).unwrap_err();
    let text = format!("{e:?}");
    assert!(
        text.contains("start_gap") && text.contains("at least 1"),
        "{text}"
    );
}

#[test]
fn a_gap_of_one_keeps_every_wanderer_off_the_start() {
    for seed in 0..40 {
        let s = Lantern::init(
            &config(serde_json::json!({ "start_gap": 1, "wanderers": 6 })),
            seed,
        )
        .unwrap();
        assert!(s.wanderers.iter().all(|w| w.mover.at != 0), "seed {seed}");
    }
}

#[test]
fn the_goals_file_tunes_the_gap_from_one() {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/lantern.goals.json"))
        .unwrap();
    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
    let params = file["params"].as_array().unwrap();
    let gap = params
        .iter()
        .find(|p| p["pointer"] == "/start_gap")
        .unwrap();
    assert_eq!(gap["min"], "1");
}
