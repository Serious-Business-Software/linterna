use game::Game;
use lantern::{Lantern, LanternConfig};

fn config(extra: serde_json::Value) -> LanternConfig {
    serde_json::from_value(extra).unwrap()
}

#[test]
fn the_player_starts_top_left_the_exit_is_bottom_right_and_wanderers_start_away() {
    for seed in 0..40 {
        let s = Lantern::init(&config(serde_json::json!({})), seed).unwrap();
        assert_eq!(s.player.at, 0);
        assert_eq!(s.exit, 15 * 11 - 1);
        assert_eq!(s.wanderers.len(), 4);
        let d = s.maze.distances(&[0]);
        let mut cells: Vec<usize> = s.wanderers.iter().map(|w| w.mover.at).collect();
        assert!(cells.iter().all(|&c| d[c] >= 6 && c != s.exit), "{cells:?}");
        cells.sort_unstable();
        cells.dedup();
        assert_eq!(cells.len(), 4, "wanderers start on distinct cells");
    }
}

#[test]
fn invalid_configs_are_rejected_naming_the_field() {
    for (json, field) in [
        (serde_json::json!({"width": 1}), "width"),
        (serde_json::json!({"height": 65}), "height"),
        (serde_json::json!({"walk_ticks": 0}), "walk_ticks"),
        (serde_json::json!({"run_ticks": 0}), "run_ticks"),
        (serde_json::json!({"wander_ticks": 0}), "wander_ticks"),
        (serde_json::json!({"loops": 1000}), "loops"),
        (
            serde_json::json!({"width": 3, "height": 3, "loops": 0, "wanderers": 9}),
            "wanderers",
        ),
    ] {
        let e = Lantern::init(&config(json), 1).expect_err("rejected");
        assert!(e.to_string().starts_with(field), "{e}");
    }
    let e = serde_json::from_value::<LanternConfig>(serde_json::json!({"nope": 1}))
        .err()
        .unwrap();
    assert!(e.to_string().contains("nope"), "{e}");
}

#[test]
fn the_shipped_config_is_the_default() {
    let shipped: LanternConfig = serde_json::from_str(include_str!("../lantern.json")).unwrap();
    assert_eq!(
        serde_json::to_value(shipped).unwrap(),
        serde_json::to_value(LanternConfig::default()).unwrap()
    );
}
