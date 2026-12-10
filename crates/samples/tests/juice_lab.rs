//! Juice lab as a game: the same inputs give the same run, a finished round replays from its recording to the hash
//! it ended on with every effect on, the presentation switches never touch the round, the rule switches wait for
//! the next round, and drawing follows the switches.

use linterna::game::render::PostPass;
use linterna::prelude::*;
use samples::juice::arena::Pad;
use samples::juice::{Effects, FLASH, JuiceLab, SWITCHES};

fn session(effects: Effects) -> Session<JuiceLab> {
    Session::<JuiceLab>::new(effects, 5, 60).unwrap()
}

/// Player one's pad, plus any other buttons held this tick: `(player, button)`.
fn inputs(pad: Pad, held: &[(usize, u16)]) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].axis = pad.axis;
    if pad.punch {
        inputs.players[0].buttons |= buttons::ACTION;
    }
    for &(player, button) in held {
        inputs.players[player].buttons |= button;
    }
    inputs
}

fn autopilot(session: &Session<JuiceLab>) -> Pad {
    session.state().arena.autopilot()
}

/// Plays the autopilot until the round is recorded.
fn finish_round(session: &mut Session<JuiceLab>) {
    for _ in 0..4000 {
        if session.state().last.is_some() {
            return;
        }
        let pad = autopilot(session);
        session.step(&inputs(pad, &[]));
    }
    panic!("no finished round: {:?}", session.state().arena);
}

/// Presses R, then plays the replay to its verdict, pressing `switch` (a player-two button) on the way.
fn replay(session: &mut Session<JuiceLab>, switch: Option<u16>) -> bool {
    session.step(&inputs(Pad::default(), &[(0, buttons::INTERACT)]));
    for tick in 0..5000 {
        if let Some(matched) = session.state().replay.and_then(|r| r.matched) {
            return matched;
        }
        let held: Vec<(usize, u16)> = switch
            .filter(|_| tick % 50 == 10)
            .map(|b| (1, b))
            .into_iter()
            .collect();
        session.step(&inputs(Pad::default(), &held));
    }
    panic!("the replay never ended");
}

#[test]
fn the_same_inputs_give_the_same_run() {
    let mut a = session(Effects::default());
    let mut b = session(Effects::default());
    for tick in 0..900u32 {
        let pad = autopilot(&a);
        let held: Vec<(usize, u16)> = (tick % 97 == 3)
            .then_some((1, SWITCHES[tick as usize % 7]))
            .into_iter()
            .collect();
        a.step(&inputs(pad, &held));
        b.step(&inputs(pad, &held));
        assert_eq!(a.hash(), b.hash(), "tick {tick}");
    }
}

#[test]
fn a_round_replays_to_its_hash_with_every_effect_on() {
    let mut session = session(Effects::ALL);
    finish_round(&mut session);
    let last = session.state().last.clone().unwrap();
    assert!(last.rules.hit_stop && last.rules.slow_motion);
    assert!(replay(&mut session, None), "the replay matches");
    assert_eq!(session.state().arena.round_hash().to_hex(), last.hash);
    assert!(session.state().arena.over);
    // Switching presentation effects while it replays changes nothing.
    for switch in [
        SWITCHES[1],
        SWITCHES[2],
        SWITCHES[4],
        SWITCHES[5],
        SWITCHES[6],
    ] {
        assert!(replay(&mut session, Some(switch)), "switching {switch}");
    }
    // A recording that was changed does not match.
    session.with_state(|state| {
        let pads = &mut state.last.as_mut().unwrap().pads;
        let left = Pad {
            axis: [-1, 0],
            punch: false,
        };
        pads.iter_mut().take(60).for_each(|p| *p = left.pack());
    });
    assert!(!replay(&mut session, None), "a changed recording fails");
}

#[test]
fn presentation_switches_leave_the_round_unchanged() {
    let mut plain = session(Effects::default());
    let mut switched = session(Effects::default());
    let presentation = [
        SWITCHES[1],
        SWITCHES[2],
        SWITCHES[4],
        SWITCHES[5],
        SWITCHES[6],
    ];
    let mut tick = 0;
    while plain.state().last.is_none() {
        let pad = autopilot(&plain);
        plain.step(&inputs(pad, &[]));
        let held: Vec<(usize, u16)> = (tick % 40 == 7)
            .then_some((1, presentation[tick / 40 % 5]))
            .into_iter()
            .collect();
        switched.step(&inputs(pad, &held));
        let (a, b) = (plain.state(), switched.state());
        assert_eq!(a.arena.round_hash(), b.arena.round_hash(), "tick {tick}");
        tick += 1;
        assert!(tick < 4000);
    }
    assert_ne!(
        switched.state().effects,
        Effects::default(),
        "something was switched"
    );
    let [a, b] = [&plain, &switched].map(|s| s.state().last.clone().unwrap().hash);
    assert_eq!(a, b, "the same recorded hash");
    assert_ne!(plain.hash(), switched.hash(), "the switches are state");
}

#[test]
fn rule_switches_wait_for_the_next_round() {
    let mut plain = session(Effects::default());
    let mut switched = session(Effects::default());
    for tick in 0..300 {
        let pad = autopilot(&plain);
        plain.step(&inputs(pad, &[]));
        let held: Vec<(usize, u16)> = match tick {
            20 => vec![(1, SWITCHES[0])],
            40 => vec![(1, SWITCHES[3])],
            _ => vec![],
        };
        switched.step(&inputs(pad, &held));
        assert_eq!(
            plain.state().arena.round_hash(),
            switched.state().arena.round_hash()
        );
    }
    let state = switched.state();
    assert!(state.effects.hit_stop && state.effects.slow_motion);
    assert!(!state.arena.rules.hit_stop && !state.arena.rules.slow_motion);
    switched.step(&inputs(Pad::default(), &[(0, buttons::START)]));
    let state = switched.state();
    assert_eq!(state.round, 2);
    assert!(state.arena.rules.hit_stop && state.arena.rules.slow_motion);
    assert_eq!(state.arena.clock, 1, "a fresh round");
}

/// The state on the tick after the first hit of a round, with `effects` switched on.
fn just_hit(effects: Effects) -> Session<JuiceLab> {
    let mut session = session(Effects::default());
    while session.state().arena.hits == 0 {
        let pad = autopilot(&session);
        session.step(&inputs(pad, &[]));
    }
    let pad = autopilot(&session);
    session.step(&inputs(pad, &[]));
    session.with_state(|state| state.effects = effects);
    session
}

fn drawn(session: &Session<JuiceLab>) -> DrawList {
    let mut list = DrawList::default();
    JuiceLab::draw(session.state(), &mut list);
    list
}

#[test]
fn drawing_follows_the_switches() {
    let (off, on) = (just_hit(Effects::default()), just_hit(Effects::ALL));
    let ring = samples::juice::arena::ring_view();
    assert_eq!(JuiceLab::view(off.state()), ring);
    assert_ne!(JuiceLab::view(on.state()), ring, "the hit shakes the view");
    let (plain, juiced) = (drawn(&off), drawn(&on));
    let flashes = |list: &DrawList| {
        (0..list.items().len())
            .filter(|&i| list.material(i).is_some_and(|m| m.material == FLASH))
            .count()
    };
    assert_eq!(flashes(&plain), 0);
    assert_eq!(flashes(&juiced), 1, "the bot that was hit flashes");
    let sparks = on.state().arena.sparks.live();
    assert!(sparks > 0);
    // Sparks draw with ids from 1000, one per live spark.
    let spark_items = |list: &DrawList| {
        list.items()
            .iter()
            .filter(|(id, _, _)| (1000..2000).contains(id))
            .count()
    };
    assert_eq!(spark_items(&plain), 0);
    assert_eq!(spark_items(&juiced), sparks, "one item per spark");

    let mut plan = RenderPlan::default();
    JuiceLab::render(off.state(), &mut plan);
    assert!(plan.passes(PostStage::World).is_empty() && plan.passes(PostStage::Final).is_empty());
    let mut plan = RenderPlan::default();
    JuiceLab::render(on.state(), &mut plan);
    assert!(matches!(
        plan.passes(PostStage::World),
        [PostPass::Bloom { .. }]
    ));
    assert!(matches!(
        plan.passes(PostStage::Final),
        [PostPass::Crt { .. }]
    ));
    assert_eq!(
        off.state().arena.round_hash(),
        on.state().arena.round_hash()
    );
}
