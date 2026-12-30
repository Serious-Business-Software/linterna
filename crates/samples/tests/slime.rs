//! The slime sample: slimes hop, split where they are shot, melt back together, and are seen to do so.

use linterna::fixed::Ray3;
use linterna::prelude::*;
use samples::slime::{EYE, SlimeState, Slimes};

/// A player who turns to the first slime, and shoots when it is in the way.
fn hunter(state: &SlimeState) -> Inputs {
    let mut inputs = Inputs::default();
    let slime = &state.slimes[0];
    let to = slime.middle().sub_sat(EYE);
    let seen = state.turn().conjugate().rotate(to.normalize_or_zero());
    let side = |v: Fx| match v {
        v if v > Fx::ratio(1, 100) => 1,
        v if v < Fx::ratio(-1, 100) => -1,
        _ => 0,
    };
    inputs.players[0].axis = [side(seen.x), side(seen.y)];
    let ahead = state.turn().rotate(Vec3Fx::NEG_Z);
    let ray = Ray3::new(EYE.sub_sat(slime.middle()), ahead, Fx::from_int(40)).unwrap();
    if slime.blob().raycast(ray).is_some() {
        inputs.players[0].buttons = buttons::ACTION;
    }
    inputs
}

fn session() -> Session<Slimes> {
    Session::new((), 1, 60).unwrap()
}

#[test]
fn a_slime_hops_and_stays_in_one_piece() {
    let mut session = session();
    let (mut highest, mut lowest) = (Fx::ZERO, Fx::ONE);
    for tick in 0..900 {
        session.step(&Inputs::default());
        let slime = &session.state().slimes[0];
        assert_eq!(slime.balls.len(), 10);
        for ball in &slime.balls {
            let far = ball.at.sub_sat(slime.middle()).length();
            assert!(far < Fx::ratio(3, 2), "{tick}: {far:?}");
            assert!(ball.at.y > Fx::ZERO);
        }
        if tick > 60 {
            highest = highest.max(slime.middle().y);
            lowest = lowest.min(slime.middle().y);
        }
    }
    assert!(highest > Fx::ratio(3, 2) && lowest < Fx::ratio(6, 10));
}

#[test]
fn shots_split_slimes_until_they_burst_and_a_new_one_falls() {
    let mut session = session();
    let mut most = 1;
    for _ in 0..60 * 60 {
        let before: usize = session.state().slimes.iter().map(|s| s.balls.len()).sum();
        let burst = session.state().burst;
        session.step(&hunter(session.state()));
        let state = session.state();
        let after: usize = state.slimes.iter().map(|s| s.balls.len()).sum();
        assert!(after == before || state.burst > burst, "no ball gets lost");
        most = most.max(state.slimes.len());
        if state.burst >= 4 && state.slimes.len() == 1 {
            break;
        }
    }
    assert!(most >= 2, "{most}");
    assert!(session.state().burst >= 4, "{}", session.state().burst);
}

#[test]
fn halves_melt_back_together() {
    let mut session = session();
    while session.state().slimes.len() == 1 {
        session.step(&hunter(session.state()));
        assert!(session.tick_index() < 1200, "no shot met it");
    }
    let split = session.tick_index();
    while session.state().slimes.len() == 2 {
        session.step(&Inputs::default());
        assert!(session.tick_index() < split + 3600, "the halves never met");
    }
    let [whole] = &session.state().slimes[..] else {
        panic!("one slime")
    };
    assert_eq!(whole.balls.len(), 10);
}

#[test]
fn the_same_inputs_give_the_same_slimes() {
    let play = || {
        let mut session = session();
        for _ in 0..600 {
            session.step(&hunter(session.state()));
        }
        session
    };
    let (one, two) = (play(), play());
    assert_eq!(one.hash(), two.hash());
    let text = serde_json::to_string(one.state()).unwrap();
    let back: SlimeState = serde_json::from_str(&text).unwrap();
    assert_eq!(&back, one.state());
}
