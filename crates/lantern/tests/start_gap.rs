//! DG-17b: the wanderers' minimum starting distance from the player is config (`start_gap`, default 6, the old
//! constant), so design by goals can tune it. The default changes nothing: the same states and hashes as before.

use fixed::StateHash;
use game::{Game, StateHasher};
use lantern::{Lantern, LanternConfig, LanternState};

fn config(extra: serde_json::Value) -> LanternConfig {
    serde_json::from_value(extra).unwrap()
}

fn hash(s: &LanternState) -> StateHash {
    let mut h = StateHasher::new();
    Lantern::hash(s, &mut h);
    h.finish()
}

#[test]
fn the_default_gap_is_six_and_naming_it_changes_nothing() {
    assert_eq!(LanternConfig::default().start_gap, 6);
    for seed in 0..20 {
        let plain = Lantern::init(&config(serde_json::json!({})), seed).unwrap();
        let named = Lantern::init(&config(serde_json::json!({ "start_gap": 6 })), seed).unwrap();
        assert_eq!(
            serde_json::to_value(&plain).unwrap(),
            serde_json::to_value(&named).unwrap()
        );
        assert_eq!(hash(&plain), hash(&named));
    }
}

#[test]
fn wanderers_start_at_least_the_gap_away() {
    for gap in [1, 3, 10, 14] {
        for seed in 0..20 {
            let s = Lantern::init(&config(serde_json::json!({ "start_gap": gap })), seed).unwrap();
            let d = s.maze.distances(&[0]);
            assert!(
                s.wanderers
                    .iter()
                    .all(|w| d[w.mover.at] >= gap && w.mover.at != s.exit),
                "gap {gap} seed {seed}"
            );
        }
    }
}

#[test]
fn a_gap_too_wide_for_the_wanderers_is_refused_naming_it() {
    let e = Lantern::init(&config(serde_json::json!({ "start_gap": 1000 })), 1).unwrap_err();
    let text = format!("{e:?}");
    assert!(
        text.contains("wanderers") && text.contains("1000"),
        "{text}"
    );
}

#[test]
fn a_different_gap_gives_a_different_start() {
    let near = Lantern::init(&config(serde_json::json!({ "start_gap": 1 })), 3).unwrap();
    let far = Lantern::init(&config(serde_json::json!({ "start_gap": 12 })), 3).unwrap();
    assert_ne!(
        hash(&near),
        hash(&far),
        "positions differ, so the hash does without hashing the gap"
    );
}

#[test]
fn the_default_gap_is_not_written_so_old_configs_keep_their_bytes() {
    let text = serde_json::to_string(&LanternConfig::default()).unwrap();
    assert!(!text.contains("start_gap"), "{text}");
    let text = serde_json::to_string(&config(serde_json::json!({ "start_gap": 9 }))).unwrap();
    assert!(text.contains("\"start_gap\":9"), "{text}");
}
