mod toy;

use game::session::Session;
use game::{Inputs, PlayerInput};
use toy::{Toy, ToyConfig};

fn input_at(t: u32) -> Inputs {
    let mut i = Inputs::default();
    i.players[0] = PlayerInput {
        axis: [(t % 3) as i8 - 1, 0],
        buttons: 0,
    };
    i
}

#[test]
fn session_clone_is_independent() {
    let mut original = Session::<Toy>::new(ToyConfig { start: 1 }, 9, 30).unwrap();
    for t in 0..100 {
        original.step(&input_at(t));
    }
    let hash_at_100 = original.hash();
    let mut clone = original.clone();
    let mut clone_hash = clone.hash();
    for t in 100..150 {
        clone_hash = clone.step(&input_at(t));
    }
    assert_eq!(original.tick_index(), 100);
    assert_eq!(original.hash(), hash_at_100);
    let mut original_hash = original.hash();
    for t in 100..150 {
        original_hash = original.step(&input_at(t));
    }
    assert_eq!(original_hash, clone_hash);
    assert_eq!(original.record(), clone.record());
}
