//! Knockabout's state hash and its fight's saved form, pinned: a scripted fight that lands hits and kicks up dust
//! must reach the same session hash and the same `Fight` JSON (puffs and camera included) as it did before the
//! game moved to the engine's screen shake and hit sparks.

use linterna::prelude::*;
use samples::brawl::flow::{Phase, Screen};
use samples::brawl::{DEFAULT, Knockabout};

fn step(s: &mut Session<Knockabout>, buttons: u16, axis: [i8; 2]) {
    let mut held = Inputs::default();
    held.players[0].buttons = buttons;
    held.players[0].axis = axis;
    s.step(&held);
    s.step(&Inputs::default());
}

fn until(s: &mut Session<Knockabout>, done: impl Fn(&Session<Knockabout>) -> bool) {
    for _ in 0..60 * 60 * 6 {
        if done(s) {
            return;
        }
        s.step(&Inputs::default());
    }
    panic!("never got there");
}

#[test]
fn a_scripted_fight_keeps_its_hash_and_saved_fight() {
    let mut s = Session::<Knockabout>::new(DEFAULT, 9, 60).unwrap();
    step(&mut s, buttons::START, [0, 0]);
    step(&mut s, 0, [1, 0]);
    step(&mut s, buttons::ACTION, [0, 0]);
    until(&mut s, |s| s.state().screen == Screen::Stages);
    step(&mut s, buttons::ACTION, [0, 0]);
    until(&mut s, |s| {
        s.state()
            .game
            .as_ref()
            .is_some_and(|m| m.phase == Phase::Fighting)
    });
    let (mut sparks, mut dust) = (false, false);
    for tick in 0..900u32 {
        let mut held = Inputs::default();
        held.players[0].axis = [1, 0];
        held.players[0].buttons = match tick % 40 {
            0 | 12 => buttons::ACTION,
            24 => buttons::SECONDARY,
            _ => 0,
        };
        s.step(&held);
        let fight = &s.state().game.as_ref().unwrap().fight;
        sparks |= fight.puffs.iter().any(|p| !p.dust);
        dust |= fight.puffs.iter().any(|p| p.dust);
        // Stop with a dust puff still showing, so the pinned fight saves one.
        if fight.hits >= 2 && sparks && fight.puffs.iter().any(|p| p.dust) {
            break;
        }
    }
    let fight = &s.state().game.as_ref().unwrap().fight;
    assert!(fight.hits >= 2, "hits: {}", fight.hits);
    assert!(sparks && dust, "sparks {sparks}, dust {dust}");
    let json = serde_json::to_string(fight).unwrap();
    // Both computed before Knockabout moved to the engine's shake and sparks.
    assert_eq!(s.hash().to_hex(), "213feb184372f37c");
    assert_eq!(json, include_str!("brawl_pinned_fight.json").trim_end());
}
