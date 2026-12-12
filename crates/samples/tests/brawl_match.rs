//! Knockabout's matches: a round opens with the brawlers' lines, the round call and the bell; the title's demo of
//! two CPUs plays a whole best of three that replays to the same hashes; a finished match replays its last round
//! from its recorded pads to the recorded hash; and the fight is drawn far to near with each brawler facing the
//! other.

use linterna::game::replay::verify;
use linterna::prelude::*;
use samples::brawl::Effects;
use samples::brawl::flow::{BrawlState, DEMO_AFTER, Mode, Phase, Screen};
use samples::brawl::look::frame_index;
use samples::brawl::{DEFAULT, Knockabout};

fn session(seed: u32) -> Session<Knockabout> {
    Session::<Knockabout>::new(DEFAULT, seed, 60).unwrap()
}

/// Holds `button` for player `p` for a tick, lets go for a tick, and returns the events of both.
fn press(s: &mut Session<Knockabout>, p: usize, button: u16) -> Vec<&'static str> {
    let mut held = Inputs::default();
    held.players[p].buttons = button;
    s.step(&held);
    let mut kinds: Vec<&str> = s.events().iter().map(|e| e.kind).collect();
    s.step(&Inputs::default());
    kinds.extend(s.events().iter().map(|e| e.kind));
    kinds
}

/// Steps idle ticks until `done` holds, collecting the events.
fn wait(
    s: &mut Session<Knockabout>,
    most: u32,
    done: impl Fn(&Session<Knockabout>) -> bool,
) -> Vec<&'static str> {
    let mut kinds = Vec::new();
    for _ in 0..most {
        if done(s) {
            return kinds;
        }
        s.step(&Inputs::default());
        kinds.extend(s.events().iter().map(|e| e.kind));
    }
    panic!("waited {most} ticks on {:?}", s.state().screen);
}

#[test]
fn a_round_opens_with_the_lines_the_call_and_the_bell() {
    let mut s = session(3);
    press(&mut s, 0, buttons::START);
    press(&mut s, 0, buttons::ACTION);
    wait(&mut s, 300, |s| s.state().screen == Screen::Stages);
    press(&mut s, 0, buttons::ACTION);
    wait(&mut s, 200, |s| s.state().screen == Screen::Match);
    let cpu = s.state().game.as_ref().unwrap().brawlers[1];
    let kinds = wait(&mut s, 600, |s| {
        s.state().game.as_ref().unwrap().phase == Phase::Fighting
    });
    let cpu_line = samples::brawl::sounds::voice(cpu, samples::brawl::sounds::Line::Intro);
    for kind in [
        "rook_intro",
        cpu_line,
        "ann_round_one",
        "ann_fight",
        "bell",
        "crowd_loop",
    ] {
        assert!(kinds.contains(&kind), "{kind} in {kinds:?}");
    }
    let at = |kind| kinds.iter().position(|k| *k == kind).unwrap();
    assert!(
        at("rook_intro") < at(cpu_line)
            && at(cpu_line) < at("ann_round_one")
            && at("ann_round_one") < at("bell")
    );
}

#[test]
fn the_title_demo_plays_a_whole_match_that_replays() {
    let run = || {
        let mut s = session(11);
        let mut hashes = Vec::new();
        for _ in 0..DEMO_AFTER + 1 {
            s.step(&Inputs::default());
        }
        assert_eq!(s.state().mode, Mode::Demo);
        assert_eq!(s.state().screen, Screen::Match);
        let mut kinds = Vec::new();
        while s.state().screen == Screen::Match {
            hashes.push(s.step(&Inputs::default()));
            kinds.extend(s.events().iter().map(|e| e.kind));
            assert!(hashes.len() < 60 * 60 * 5, "the demo match never ended");
        }
        (s, hashes, kinds)
    };
    let (s, a, kinds) = run();
    let (_, b, _) = run();
    assert_eq!(a, b);
    let game = s.state().game.as_ref().unwrap();
    let winner = game.winner.expect("a winner");
    assert_eq!(game.wins[winner], 2);
    assert_eq!(s.state().screen, Screen::Victory);
    for kind in ["ann_knockout", "crowd_cheer", "victory", "punch_light"] {
        assert!(kinds.contains(&kind), "{kind}");
    }
    assert_eq!(verify::<Knockabout>(&s.record()).unwrap(), None);
}

#[test]
fn a_finished_match_replays_its_last_round_to_the_recorded_hash() {
    let mut s = Session::<Knockabout>::new(Effects::ALL, 6, 60).unwrap();
    press(&mut s, 0, buttons::START);
    press(&mut s, 0, buttons::ACTION);
    wait(&mut s, 300, |s| s.state().screen == Screen::Stages);
    press(&mut s, 0, buttons::ACTION);
    // Player one stands still; the CPU wins two rounds.
    let kinds = wait(&mut s, 60 * 60 * 6, |s| s.state().screen == Screen::Victory);
    let cpu = s.state().picked[1].unwrap();
    let kinds_after = wait(&mut s, 200, |s| s.state().t > 160);
    assert!(kinds.contains(&"victory"));
    assert!(
        kinds_after.contains(&samples::brawl::sounds::wins(cpu)),
        "{kinds_after:?}"
    );
    let last = s.state().last.clone().expect("a recording");
    assert_eq!(last.round, 2);
    press(&mut s, 0, buttons::INTERACT);
    assert!(s.state().replay.is_some());
    wait(&mut s, 60 * 60 * 2, |s| {
        s.state().replay.as_ref().unwrap().matched.is_some()
    });
    assert_eq!(s.state().replay.as_ref().unwrap().matched, Some(true));
    assert_eq!(
        s.state()
            .replay
            .as_ref()
            .unwrap()
            .fight
            .round_hash()
            .to_hex(),
        last.hash
    );
    press(&mut s, 0, buttons::ACTION);
    assert!(s.state().replay.is_none());
    press(&mut s, 0, buttons::ACTION);
    assert_eq!(s.state().screen, Screen::Select, "Enter for a rematch");
}

#[test]
fn the_fight_is_drawn_far_to_near_facing_each_other() {
    assert_eq!(
        [0, 1, 2, 3, 4, 5].map(|t| frame_index(&[2, 3], t, true)),
        [0, 0, 1, 1, 1, 0]
    );
    assert_eq!(frame_index(&[2, 3], 40, false), 1);
    let mut s = session(11);
    for _ in 0..DEMO_AFTER + 1 {
        s.step(&Inputs::default());
    }
    let mut checked = 0;
    while s.state().screen == Screen::Match && checked < 20 {
        s.step(&Inputs::default());
        let state: &BrawlState = s.state();
        let fight = state.shown().unwrap();
        let [a, b] = &fight.fighters;
        if a.pos.y == b.pos.y || a.brawler == b.brawler {
            continue;
        }
        let mut out = DrawList::default();
        Knockabout::draw(state, &mut out);
        let bodies: Vec<(usize, bool)> = out
            .items()
            .iter()
            .filter_map(|(_, _, item)| match item {
                DrawItem::Sprite { sprite, flip_x, .. } => {
                    let n = fight
                        .fighters
                        .iter()
                        .position(|f| f.brawler.sprite() == *sprite)?;
                    Some((n, *flip_x))
                }
                _ => None,
            })
            .collect();
        assert_eq!(bodies.len(), 2, "{bodies:?}");
        let far = usize::from(b.pos.y > a.pos.y);
        assert_eq!(bodies[0].0, far, "the deeper fighter is drawn first");
        for (n, flip) in bodies {
            assert_eq!(flip, !fight.fighters[n].right);
        }
        checked += 1;
    }
    assert_eq!(checked, 20);
}
