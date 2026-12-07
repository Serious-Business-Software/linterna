//! Editing a session's state, for tests: the edit shows in the state and hash at once, the session remembers the
//! first tick it was edited at (its replay only verifies up to there), seeking back to the edited tick keeps the
//! edit, an edit after a seek drops the recorded future, and stepping on from before an edit replaces it.

mod toy;

use game::session::Session;
use game::{Inputs, PlayerInput, buttons};
use toy::{Toy, ToyConfig};

fn press() -> Inputs {
    let mut i = Inputs::default();
    i.players[0] = PlayerInput {
        axis: [1, 0],
        buttons: buttons::ACTION,
    };
    i
}

fn session() -> Session<Toy> {
    Session::<Toy>::new(ToyConfig { start: 1 }, 9, 4).unwrap()
}

#[test]
fn an_unedited_session_says_so() {
    let mut s = session();
    s.step(&press());
    assert_eq!(s.edited_at(), None);
}

#[test]
fn an_edit_shows_at_once_and_is_remembered() {
    let mut s = session();
    for _ in 0..3 {
        s.step(&press());
    }
    let before = s.hash();
    let old = s.with_state(|state| std::mem::replace(&mut state.counter, 5_000_000));
    assert!(old < 5_000_000);
    assert_eq!(s.state().counter, 5_000_000);
    assert_ne!(s.hash(), before);
    assert_eq!(s.edited_at(), Some(3));
    assert_eq!(s.tick_index(), 3);
    s.step(&press());
    assert!(s.state().counter > 5_000_000);
    s.with_state(|state| state.counter = 0);
    assert_eq!(s.edited_at(), Some(3), "the first edit is kept");
}

#[test]
fn seeking_back_to_the_edit_keeps_it_and_before_it_does_not() {
    let mut s = session();
    for _ in 0..6 {
        s.step(&press());
    }
    s.with_state(|state| state.counter = 7);
    let edited = s.hash();
    for _ in 0..5 {
        s.step(&press());
    }
    let later = s.hash();
    assert_eq!(s.seek(6).unwrap(), edited);
    assert_eq!(s.state().counter, 7);
    assert_eq!(s.seek(11).unwrap(), later);
    s.seek(5).unwrap();
    assert!(s.state().counter != 7);
}

#[test]
fn an_edit_after_a_seek_drops_the_recorded_future() {
    let mut s = session();
    for _ in 0..8 {
        s.step(&press());
    }
    s.seek(3).unwrap();
    s.with_state(|state| state.counter = 1);
    assert_eq!(s.record().inputs.len(), 3);
    assert!(s.seek(4).is_err());
    assert_eq!(s.seek(3).unwrap(), s.hash());
    assert_eq!(s.state().counter, 1);
}

#[test]
fn stepping_on_from_before_an_edit_replaces_it() {
    let mut s = session();
    for _ in 0..6 {
        s.step(&press());
    }
    s.with_state(|state| state.counter = 7);
    s.seek(5).unwrap();
    assert_eq!(s.edited_at(), Some(6), "seeking alone keeps the edit");
    s.step(&press());
    assert_eq!(s.edited_at(), None);
    assert!(s.state().counter != 7);
}
