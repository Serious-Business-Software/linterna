use game::{Game, StateHasher};
use pong::{Pong, PongConfig};

fn config(json: serde_json::Value) -> PongConfig {
    serde_json::from_value(json).unwrap()
}

#[test]
fn a_paddle_that_could_jump_a_ball_radius_per_tick_is_rejected() {
    // 18.5 units per second is about 0.308 per tick, above the ball radius (0.3).
    for field in ["paddle_speed", "bot_speed"] {
        let e = Pong::init(&config(serde_json::json!({ field: "18.5" })), 1).expect_err("rejected");
        assert!(e.to_string().starts_with(field), "{e}");
        assert!(Pong::init(&config(serde_json::json!({ field: "17.5" })), 1).is_ok());
    }
}

fn hash_with(json: serde_json::Value) -> fixed::StateHash {
    let s = Pong::init(&config(json), 1).unwrap();
    let mut h = StateHasher::new();
    Pong::hash(&s, &mut h);
    h.finish()
}

#[test]
fn the_hash_covers_the_params() {
    let base = hash_with(serde_json::json!({}));
    for change in [
        serde_json::json!({"paddle_speed": "15"}),
        serde_json::json!({"ball_speed_step": "1"}),
        serde_json::json!({"ball_speed_max": "30"}),
        serde_json::json!({"serve_delay_ticks": 10}),
        serde_json::json!({"win_score": 3}),
        serde_json::json!({"bot_reaction_ticks": 3}),
        serde_json::json!({"bot_speed": "8"}),
        serde_json::json!({"p1": "bot"}),
    ] {
        assert_ne!(hash_with(change.clone()), base, "{change}");
    }
}
