//! Knockabout's menus: the title leads through the brawler and stage select into a match with the announcer calling
//! each pick, Back goes back, two players pick for themselves, the title starts a demo when left alone, and keys 1
//! to 7 and 0 switch the effects.

use linterna::bindings::{Action, ActionMap, InputSource};
use linterna::prelude::*;
use samples::brawl::flow::{DEMO_AFTER, Mode, Phase, Screen};
use samples::brawl::roster::{Brawler, Stage};
use samples::brawl::{BINDINGS, DEFAULT, Knockabout};
use samples::juice::Effects;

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

fn tap(s: &mut Session<Knockabout>, p: usize, axis: [i8; 2]) -> Vec<&'static str> {
    let mut held = Inputs::default();
    held.players[p].axis = axis;
    s.step(&held);
    let kinds = s.events().iter().map(|e| e.kind).collect();
    s.step(&Inputs::default());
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
fn the_menus_lead_into_a_match() {
    let mut s = session(3);
    s.step(&Inputs::default());
    assert_eq!(s.events()[0].kind, "music_title");
    let calls = wait(&mut s, 60, |s| s.state().t > 40);
    assert!(calls.contains(&"ann_knockabout"), "{calls:?}");
    let kinds = press(&mut s, 0, buttons::START);
    assert_eq!(s.state().screen, Screen::Select);
    assert_eq!(s.state().mode, Mode::Solo);
    assert!(kinds.contains(&"ann_choose_your_brawler"), "{kinds:?}");
    // Either half of the keyboard moves the cursor when alone against the CPU.
    assert!(tap(&mut s, 1, [1, 0]).contains(&"menu_move"));
    assert_eq!(s.state().cursor[0], 1);
    let kinds = press(&mut s, 0, buttons::ACTION);
    assert_eq!(s.state().picked[0], Some(Brawler::Pip));
    assert!(kinds.contains(&"ann_pip"), "{kinds:?}");
    let kinds = wait(&mut s, 300, |s| s.state().screen == Screen::Stages);
    let cpu = s.state().picked[1].expect("the CPU picked");
    assert!(
        kinds.contains(&samples::brawl::sounds::called(cpu)),
        "{kinds:?}"
    );
    tap(&mut s, 0, [1, 0]);
    let kinds = press(&mut s, 0, buttons::ACTION);
    assert!(kinds.contains(&"ann_the_harbour"), "{kinds:?}");
    let kinds = wait(&mut s, 200, |s| s.state().screen == Screen::Match);
    assert!(kinds.contains(&"music_harbor"), "{kinds:?}");
    let game = s.state().game.as_ref().unwrap();
    assert_eq!(
        (game.brawlers, game.stage),
        ([Brawler::Pip, cpu], Stage::Harbor)
    );
    assert!(game.cpus[0].is_none() && game.cpus[1].is_some());
    assert_eq!(game.phase, Phase::Intro);
}

#[test]
fn back_goes_back_and_two_players_both_pick() {
    let mut s = session(4);
    press(&mut s, 0, buttons::START);
    press(&mut s, 0, buttons::BACK);
    assert_eq!(s.state().screen, Screen::Title);
    tap(&mut s, 0, [0, -1]);
    assert_eq!(s.state().choice, 1);
    press(&mut s, 0, buttons::START);
    assert_eq!(s.state().mode, Mode::Versus);
    tap(&mut s, 1, [-1, 0]);
    press(&mut s, 1, buttons::ACTION);
    assert_eq!(
        s.state().picked,
        [None, Some(Brawler::Rook)],
        "player two's cursor starts on Pip"
    );
    press(&mut s, 1, buttons::SECONDARY);
    assert_eq!(s.state().picked, [None, None], "player two takes it back");
    press(&mut s, 1, buttons::ACTION);
    press(&mut s, 0, buttons::ACTION);
    assert_eq!(s.state().picked, [Some(Brawler::Rook), Some(Brawler::Rook)]);
    wait(&mut s, 200, |s| s.state().screen == Screen::Stages);
    press(&mut s, 0, buttons::ACTION);
    wait(&mut s, 200, |s| s.state().screen == Screen::Match);
    assert!(
        s.state()
            .game
            .as_ref()
            .unwrap()
            .cpus
            .iter()
            .all(Option::is_none)
    );
}

#[test]
fn the_title_starts_a_demo_of_two_cpus_when_left_alone() {
    let mut s = session(11);
    for _ in 0..DEMO_AFTER + 1 {
        s.step(&Inputs::default());
    }
    assert_eq!(
        (s.state().mode, s.state().screen),
        (Mode::Demo, Screen::Match)
    );
    assert!(
        s.state()
            .game
            .as_ref()
            .unwrap()
            .cpus
            .iter()
            .all(Option::is_some)
    );
}

#[test]
fn the_number_keys_switch_the_effects() {
    let map = ActionMap::from_json(BINDINGS).expect("the bindings parse");
    let key = |token: &str| vec![InputSource::parse(token).unwrap()];
    assert_eq!(map.sources(2, Action::Action), key("key:Digit1"));
    assert_eq!(map.sources(2, Action::Sleep), key("key:Digit7"));
    assert_eq!(map.sources(3, Action::Action), key("key:Digit0"));
    assert!(
        map.sources(1, Action::Secondary)
            .contains(&InputSource::parse("key:KeyL").unwrap())
    );
    let mut s = session(1);
    let on = s.state().effects;
    assert!(on.hit_stop && on.shake && on.particles && on.slow_motion);
    press(&mut s, 2, buttons::RUN);
    assert!(!s.state().effects.particles, "key 5 switches the sparks");
    press(&mut s, 3, buttons::ACTION);
    assert_eq!(s.state().effects, Effects::ALL);
}
