//! The dig sample shows what the drill would take, when there is something worth taking, and red when it is refused.

use linterna::prelude::*;
use samples::dig::{Dig, DigConfig};

/// A player who flies up to the hill without drilling.
fn at_the_hill(chunks: u32) -> Session<Dig> {
    let mut session = Session::<Dig>::new(DigConfig { chunks }, 1, 60).unwrap();
    let mut ahead = Inputs::default();
    ahead.players[0].axis = [0, 1];
    for _ in 0..200 {
        session.step(&ahead);
    }
    session
}

fn drill(session: &mut Session<Dig>) {
    let mut inputs = Inputs::default();
    inputs.players[0].buttons = buttons::ACTION;
    session.step(&inputs);
}

#[test]
fn the_ground_ahead_is_shown_until_it_is_dug() {
    let mut session = at_the_hill(512);
    let hash = session.hash();
    let (preview, _) = session.state().preview().unwrap();
    assert!(preview.triangles.len() > 100);
    assert_eq!(session.hash(), hash);
    drill(&mut session);
    assert_eq!(session.state().preview(), None);
    // Nothing to dig from where the player starts.
    let start = Session::<Dig>::new(DigConfig::default(), 1, 60).unwrap();
    assert_eq!(start.state().preview(), None);
}

#[test]
fn ground_that_is_too_hard_is_shown_in_red() {
    let (_, soft) = at_the_hill(512).state().preview().unwrap();
    let (_, hard) = at_the_hill(1).state().preview().unwrap();
    assert!(hard.g < 100 && soft.g > 200);
}
