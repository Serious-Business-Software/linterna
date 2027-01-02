//! `Session::advance` is a tick without the hash of the state, which a small console has no time for. Everything else
//! is as after `Session::step`.

mod toy;

use fixed::{Fx, WorldPos};
use game::session::Session;
use game::{Inputs, MouseInput, PlayerInput, UiAction, WidgetId, buttons};
use toy::{Toy, ToyConfig};

fn input_at(t: u32) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0] = PlayerInput {
        axis: [(t % 3) as i8 - 1, (t % 5) as i8 - 2],
        buttons: if t.is_multiple_of(7) {
            buttons::ACTION
        } else {
            0
        },
    };
    // Some that a tick does not get as they are: a mouse in another chunk, and a button that is not there.
    if t % 4 == 1 {
        inputs.mouse = Some(MouseInput {
            pos: WorldPos {
                chunk: [0, 0],
                local: [Fx::from_int(2000), Fx::from_int(-5)],
            },
            ..MouseInput::default()
        });
    }
    if t % 11 == 3 {
        inputs.ui = Some(UiAction::Activate(WidgetId::of("nowhere", 0)));
    }
    inputs
}

#[test]
fn a_tick_without_its_hash_is_the_same_tick() {
    let config = || ToyConfig { start: 1 };
    let mut stepped = Session::<Toy>::unrecorded(config(), 9).unwrap();
    let mut advanced = Session::<Toy>::unrecorded(config(), 9).unwrap();
    for t in 0..200 {
        let hash = stepped.step(&input_at(t));
        advanced.advance(&input_at(t));
        assert_eq!(advanced.hash(), hash, "tick {t}");
        assert_eq!(advanced.tick_index(), stepped.tick_index());
        let output = |s: &Session<Toy>| format!("{:?} {:?}", s.events(), s.ui_rejection());
        assert_eq!(output(&advanced), output(&stepped), "tick {t}");
    }
}

#[test]
fn a_recorded_session_keeps_its_hashes() {
    let config = || ToyConfig { start: 1 };
    let mut stepped = Session::<Toy>::new(config(), 9, 20).unwrap();
    let mut advanced = Session::<Toy>::new(config(), 9, 20).unwrap();
    for t in 0..50 {
        stepped.step(&input_at(t));
        advanced.advance(&input_at(t));
    }
    assert_eq!(advanced.record().hashes, stepped.record().hashes);
    assert_eq!(advanced.seek(31).unwrap(), stepped.seek(31).unwrap());
}
