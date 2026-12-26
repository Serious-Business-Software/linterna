//! Online play carries no crank, as it carries no motion: every peer drops it, so all of them agree.

use game::crank::Crank;
use game::{Inputs, NetInputs};
use netplay::wire::{decode_merged_run, encode_merged_run};
use netplay::{local_slots, merge};

fn tick(angle: Option<u16>) -> Inputs {
    let mut inputs = Inputs {
        crank: angle.map(|angle| Crank {
            angle,
            change: 5,
            docked: false,
        }),
        ..Inputs::default()
    };
    inputs.players[0].buttons = 1;
    inputs
}

#[test]
fn a_merged_tick_has_no_crank_and_a_run_of_them_costs_nothing() {
    let slots = local_slots(&tick(Some(900)), 0b0001).map(Option::unwrap_or_default);
    let (merged, _) = merge(&slots, 0b0001);
    assert_eq!((merged.players[0].buttons, merged.crank), (1, None));

    let online = |angle| Inputs {
        net: Some(NetInputs {
            present: 1,
            ui_player: 0,
            pointers: [None; 4],
        }),
        ..tick(angle)
    };
    let (mut turning, mut still) = (Vec::new(), Vec::new());
    let run: Vec<Inputs> = (0..40).map(|a| online(Some(a))).collect();
    encode_merged_run(&run, &mut turning).unwrap();
    encode_merged_run(&[online(None); 40], &mut still).unwrap();
    assert_eq!(turning, still);
    assert_eq!(decode_merged_run(&turning, 40).unwrap(), [online(None); 40]);
}
