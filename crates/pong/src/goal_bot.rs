//! `PongTracker`, Pong's goal bot (design by goals): the logic of [`crate::bot`] steering a human paddle, with no
//! delay of its own, so the skill layer supplies the reaction time.

use crate::bot::paddle_delta;
use crate::{Pong, PongConfig, PongState};
use fixed::Rng;
use goals::{Bot, Intent};

/// Follows the ball's current y with the paddle of its slot (0 is the left paddle, 1 the right).
pub struct PongTracker {
    side: usize,
}

impl Bot<Pong> for PongTracker {
    fn start(_config: &PongConfig, _state: &PongState, slot: u8) -> PongTracker {
        PongTracker {
            side: usize::from(slot.min(1)),
        }
    }

    fn intent(&mut self, state: &PongState, _tick: u32, _rng: &mut Rng) -> Intent {
        let step = state.params.paddle_step;
        let delta = paddle_delta(Some(state.ball[1]), state.paddle_y[self.side], step);
        let mut intent = Intent::default();
        // A full step only when the ball is at least half a step away, so the paddle settles instead of shaking.
        if delta.abs() * 2 >= step {
            intent.player.axis[1] = delta.signum() as i8;
        }
        intent
    }
}
