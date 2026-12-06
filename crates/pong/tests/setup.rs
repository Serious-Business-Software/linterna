use game::{Game, Inputs, TickCtx};
use pong::{Pong, PongConfig, PongState};

const ONE: i32 = 65536;

fn config(extra: serde_json::Value) -> PongConfig {
    let mut base = serde_json::json!({});
    for (k, v) in extra.as_object().unwrap() {
        base[k] = v.clone();
    }
    serde_json::from_value(base).unwrap()
}

fn fresh(extra: serde_json::Value) -> PongState {
    Pong::init(&config(extra), 1).unwrap()
}

fn tick(s: &mut PongState, inputs: &Inputs, t: u32) -> Vec<&'static str> {
    let mut ctx = TickCtx::new(1, t);
    Pong::tick(s, inputs, &mut ctx);
    ctx.events().iter().map(|e| e.kind).collect()
}

#[test]
fn invalid_configs_are_rejected_naming_the_field() {
    for (json, field) in [
        (serde_json::json!({"ball_speed": "0"}), "ball_speed"),
        (serde_json::json!({"win_score": 0}), "win_score"),
        (serde_json::json!({"paddle_speed": "fast"}), "paddle_speed"),
        (
            serde_json::json!({"ball_speed": "20", "ball_speed_max": "10"}),
            "ball_speed_max",
        ),
    ] {
        let e = Pong::init(&config(json), 1).expect_err("rejected");
        assert!(e.to_string().starts_with(field), "{e}");
    }
    let e = serde_json::from_value::<PongConfig>(serde_json::json!({"nope": 1}))
        .err()
        .unwrap();
    assert!(e.to_string().contains("nope"), "{e}");
}

#[test]
fn paddles_move_with_the_axis_and_stay_in_the_arena() {
    let mut s = fresh(serde_json::json!({"p1": "human", "p2": "human"}));
    let mut up = Inputs::default();
    up.players[0].axis = [0, 1];
    up.players[1].axis = [0, -1];
    for t in 0..200 {
        tick(&mut s, &up, t);
    }
    assert_eq!(s.paddle_y, [7 * ONE + ONE / 2, -7 * ONE - ONE / 2]);
}
