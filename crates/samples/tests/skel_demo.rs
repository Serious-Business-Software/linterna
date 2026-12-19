//! `skel_demo` takes its buttons (skeletal animation contract, rule 28): Secondary turns the aim layer on and off,
//! Action plays hurt with walking queued after it, and the x axis turns the skeleton.

use linterna::prelude::*;
use samples::skel_demo::{SkelDemo, SkelDemoConfig};

fn input(axis: i8, buttons: u16) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0] = PlayerInput {
        axis: [axis, 0],
        buttons,
    };
    inputs
}

#[test]
fn the_demo_takes_its_buttons() {
    let mut session =
        Session::<SkelDemo>::new(SkelDemoConfig::default(), 1, 64).expect("a session");
    session.step(&input(0, 0));
    session.step(&input(0, buttons::SECONDARY));
    let aiming = |s: &Session<SkelDemo>| {
        s.state()
            .hero
            .anim()
            .tracks
            .get(1)
            .is_some_and(|t| t.current.is_some())
    };
    assert!(aiming(&session), "Secondary turns the aim layer on");
    session.step(&input(0, 0));
    session.step(&input(0, buttons::SECONDARY));
    for _ in 0..10 {
        session.step(&input(0, 0));
    }
    assert!(!aiming(&session), "and off");
    session.step(&input(-1, buttons::ACTION));
    let state = session.state_json().expect("state JSON");
    assert_eq!(state["hero"]["tracks"][0]["current"]["animation"], "hurt");
    assert_eq!(state["hero"]["tracks"][0]["queue"][0]["animation"], "walk");
    assert_eq!(state["hero"]["flip_x"], true);
}
