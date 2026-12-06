use game::{Game, Inputs, TickCtx};
use pong::{Pong, PongConfig};

fn config(json: serde_json::Value) -> PongConfig {
    serde_json::from_value(json).unwrap()
}

#[test]
fn the_ball_history_is_a_ring_that_hashes_oldest_first() {
    let mut s = Pong::init(&config(serde_json::json!({"bot_reaction_ticks": 2})), 1).unwrap();
    assert_eq!(s.ball_y_oldest_first().count(), 0);
    for (t, y) in [1, 2, 3, 4].into_iter().enumerate() {
        // Still serving, so the ball does not move; the tick records whatever y it has.
        s.ball[1] = y;
        let mut ctx = TickCtx::new(1, t as u32);
        Pong::tick(&mut s, &Inputs::default(), &mut ctx);
    }
    assert_eq!(s.ball_y_oldest_first().collect::<Vec<_>>(), [2, 3, 4]);
    assert_eq!(s.ball_y_ring.len(), 3);
}
