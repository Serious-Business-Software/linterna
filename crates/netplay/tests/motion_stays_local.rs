//! Online play carries no motion and no fingers (PH-1): every peer drops both, so all of them agree.

use game::input::Finger;
use game::motion::Motion;
use game::{Inputs, NetInputs, PlayerInput};
use netplay::wire::{
    decode_merged_inputs, decode_merged_run, encode_merged_inputs, encode_merged_run,
};
use netplay::{local_slots, merge};

/// A tick with a button down, and with motion and a finger when `x` is given.
fn tick(x: Option<i16>) -> Inputs {
    let mut inputs = Inputs {
        motion: x.map(|x| Motion {
            down: [0, -64, 0],
            turned: [x, 0, 0],
            push: 3,
        }),
        ..Inputs::default()
    };
    inputs.fingers[0] = x.map(|x| Finger { pos: [x, 20] });
    inputs.players[0] = PlayerInput {
        axis: [1, 0],
        buttons: 1,
    };
    inputs
}

#[test]
fn a_merged_tick_has_no_motion_or_fingers() {
    let slots = local_slots(&tick(Some(9)), 0b0001).map(Option::unwrap_or_default);
    let (merged, _) = merge(&slots, 0b0001);
    assert_eq!(merged.players[0].buttons, 1);
    assert_eq!((merged.motion, merged.fingers), (None, [None; 5]));
}

#[test]
fn the_wire_drops_both_and_a_run_of_them_costs_nothing() {
    let online = |x| Inputs {
        net: Some(NetInputs {
            present: 1,
            ui_player: 0,
            pointers: [None; 4],
        }),
        ..tick(x)
    };
    let mut one = Vec::new();
    encode_merged_inputs(&online(Some(5)), &mut one).unwrap();
    assert_eq!(decode_merged_inputs(&one).unwrap(), online(None));

    let (mut moving, mut still) = (Vec::new(), Vec::new());
    let run: Vec<Inputs> = (0..40).map(|x| online(Some(x))).collect();
    encode_merged_run(&run, &mut moving).unwrap();
    encode_merged_run(&[online(None); 40], &mut still).unwrap();
    assert_eq!(moving, still);
    assert_eq!(decode_merged_run(&moving, 40).unwrap(), [online(None); 40]);
}
