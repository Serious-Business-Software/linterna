//! A window can play back a recording's inputs instead of the player's, faster than real time (F-86).

use game::{Inputs, buttons};
use runtime::game_runner::ReplayInputs;

fn pressed() -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].buttons = buttons::ACTION;
    inputs
}

#[test]
fn each_tick_gets_its_recorded_input_until_the_recording_ends() {
    let replay = ReplayInputs {
        inputs: vec![Inputs::default(), pressed()],
        speed: 1,
    };
    assert_eq!(replay.at(0), Some(Inputs::default()));
    assert_eq!(replay.at(1), Some(pressed()));
    assert_eq!(replay.at(2), None);
}

#[test]
fn speed_multiplies_the_ticks_due_and_zero_means_real_time() {
    let fast = ReplayInputs {
        inputs: vec![],
        speed: 4,
    };
    assert_eq!(fast.ticks_for(1), 4);
    assert_eq!(fast.ticks_for(3), 12);
    let zero = ReplayInputs {
        inputs: vec![],
        speed: 0,
    };
    assert_eq!(zero.ticks_for(2), 2);
}
