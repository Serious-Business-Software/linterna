//! The scripted opponent: it follows the ball's y from a few ticks ago, at a capped speed, using only game state.

use fixed::Fx;

/// How far (raw units, signed) a bot's paddle moves this tick. `target` is the oldest recorded ball y, which is the
/// ball position `bot_reaction` ticks ago once the history has filled.
pub fn paddle_delta(target: Option<i32>, paddle_y: i32, max_step: i32) -> i32 {
    match target {
        Some(t) => Fx(t).sub(Fx(paddle_y)).0.clamp(-max_step, max_step),
        None => 0,
    }
}
