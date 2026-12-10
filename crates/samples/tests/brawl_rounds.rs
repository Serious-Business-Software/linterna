//! How a Knockabout round ends: a knockout plays the fall and runs on before the round is over, the clock decides
//! on health, nothing lands once it is decided, and a knockout that decides the match plays in slow motion when
//! that rule is on.

use linterna::prelude::*;
use samples::brawl::fight::{Act, Cue, Fight, MAX_HP, Pad, ROUND_TICKS, Rules};
use samples::brawl::roster::Brawler;

const RULES: Rules = Rules {
    hit_stop: false,
    slow_motion: false,
};

fn ready(rules: Rules, deciding: [bool; 2]) -> Fight {
    let mut f = Fight::new(rules, 3, [Brawler::Rook, Brawler::Pip], deciding);
    f.fighters[0].pos = Vec2Fx::new(Fx::from_int(-18), Fx::from_int(-90));
    f.fighters[1].pos = Vec2Fx::new(Fx::from_int(18), Fx::from_int(-90));
    f.fighters[1].hp = 5;
    f
}

fn heavy() -> Pad {
    Pad {
        heavy: true,
        ..Pad::default()
    }
}

/// Throws one heavy with fighter one and steps until the round is decided, returning the cues and the ticks.
fn knock_out(f: &mut Fight) -> (Vec<Cue>, u32) {
    let mut cues = Vec::new();
    let mut ticks = 0;
    f.step([heavy(), Pad::default()]);
    while f.outcome.is_none() && ticks < 200 {
        f.step([Pad::default(); 2]);
        cues.extend(f.cues.iter().copied());
        ticks += 1;
    }
    (cues, ticks)
}

#[test]
fn a_knockout_ends_the_round_after_the_fall() {
    let mut f = ready(RULES, [false, false]);
    let (mut cues, _) = knock_out(&mut f);
    assert_eq!(f.fighters[1].act, Act::Ko);
    assert!(cues.contains(&Cue::Ko(Brawler::Pip)), "{cues:?}");
    let outcome = f.outcome.expect("an outcome");
    assert_eq!(outcome.winner, Some(0));
    assert!(outcome.ko && outcome.perfect);
    for _ in 0..40 {
        f.step([Pad::default(); 2]);
        cues.extend(f.cues.iter().copied());
    }
    assert!(cues.contains(&Cue::Fall), "{cues:?}");
    assert!(!f.over, "the round runs on while the body lands");
    let mut ticks = 0;
    while !f.over {
        f.step([heavy(), heavy()]);
        ticks += 1;
        assert!(ticks < 400, "the round never ended");
    }
    assert_eq!(f.fighters[0].hp, MAX_HP, "nothing lands after the knockout");
    assert_eq!(
        f.fighters[0].act,
        Act::Idle,
        "the pads are ignored once decided"
    );
}

#[test]
fn the_clock_ends_a_round_on_health() {
    let mut f = Fight::new(RULES, 3, [Brawler::Ember, Brawler::Clank], [false; 2]);
    f.fighters[0].hp = 40;
    let mut timed = false;
    for _ in 0..ROUND_TICKS {
        assert!(f.outcome.is_none());
        f.step([Pad::default(); 2]);
        timed |= f.cues.contains(&Cue::Time);
    }
    assert_eq!(f.time_left(), 0);
    let outcome = f.outcome.expect("time");
    assert_eq!(
        (outcome.winner, outcome.ko, outcome.perfect),
        (Some(1), false, true)
    );
    assert!(timed);
    let mut even = Fight::new(RULES, 3, [Brawler::Ember, Brawler::Clank], [false; 2]);
    for _ in 0..ROUND_TICKS {
        even.step([Pad::default(); 2]);
    }
    assert_eq!(even.outcome.unwrap().winner, None, "a draw");
}

#[test]
fn the_deciding_knockout_plays_in_slow_motion() {
    let slow = Rules {
        hit_stop: true,
        slow_motion: true,
    };
    let mut deciding = ready(slow, [true, false]);
    knock_out(&mut deciding);
    assert!(deciding.time.slow_motion_left() > 0, "slow motion");
    let mut not = ready(slow, [false, true]);
    knock_out(&mut not);
    assert_eq!(
        not.time.slow_motion_left(),
        0,
        "only a match-deciding knockout"
    );
    let mut off = ready(RULES, [true, false]);
    knock_out(&mut off);
    assert_eq!(off.time.slow_motion_left(), 0, "only with the rule on");
}
