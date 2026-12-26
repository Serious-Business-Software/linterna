//! What the crank, the fish and the jellyfish do.

use dropline::{Config, DropLine, Fish, Kind, LINE, Phase, SUB, State};
use handheld::prelude::*;

fn game() -> Session<DropLine> {
    let mut session = Session::<DropLine>::new(Config::default(), 3, 0).unwrap();
    session.step(&pressed(buttons::ACTION));
    assert_eq!(session.state().phase, Phase::Fishing);
    session.step(&Inputs::default());
    session
}

fn pressed(button: u16) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].buttons = button;
    inputs
}

fn cranked(change: i16) -> Inputs {
    let crank = Crank {
        change,
        ..Crank::default()
    };
    Inputs {
        crank: Some(crank),
        ..Inputs::default()
    }
}

fn axis(x: i8, y: i8) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].axis = [x, y];
    inputs
}

/// The rules on a state of our own, one tick at a time.
fn tick(state: &mut State, inputs: &Inputs) -> Vec<&'static str> {
    let mut ctx = TickCtx::new(1, state.now);
    DropLine::tick(state, inputs, &mut ctx);
    ctx.events().iter().map(|event| event.kind).collect()
}

/// A game with nothing in the water.
fn empty() -> State {
    let mut state = game().state().clone();
    state.fish.clear();
    state
}

/// One that hangs still at the hook.
fn at_hook(state: &State, kind: Kind) -> Fish {
    let (x, y, speed) = (state.hook, state.line, 0);
    Fish { kind, x, y, speed }
}

#[test]
fn a_turn_of_the_crank_is_sixty_pixels_of_line() {
    let mut state = empty();
    let start = state.line;
    let clicks: usize = (0..36)
        .map(|_| tick(&mut state, &cranked(1_000)).len())
        .sum();
    assert!(
        (state.line - start - 60 * SUB).abs() < SUB / 4,
        "{}",
        state.line - start
    );
    assert_eq!(clicks, 12);
    for _ in 0..36 {
        tick(&mut state, &cranked(-1_000));
    }
    assert!((state.line - start).abs() < SUB / 4);
    for _ in 0..200 {
        tick(&mut state, &cranked(32_767));
    }
    assert_eq!(state.line, LINE[1] * SUB, "all of it is out");
    assert_eq!(
        tick(&mut state, &cranked(32_767)),
        [""; 0],
        "and the reel is silent"
    );
}

#[test]
fn the_buttons_do_without_a_crank() {
    let mut state = empty();
    let start = [state.line, state.boat];
    for _ in 0..30 {
        tick(&mut state, &axis(1, -1));
    }
    assert!(state.line > start[0] + 60 * SUB && state.boat == start[1] + 60 * SUB);
    let mut docked = axis(0, 1);
    let folded = Crank {
        docked: true,
        ..Crank::default()
    };
    docked.crank = Some(folded);
    let deep = state.line;
    tick(&mut state, &docked);
    assert!(state.line < deep, "a folded crank leaves it to the buttons");
}

#[test]
fn a_catch_is_worth_its_weight() {
    let mut pulled = Vec::new();
    for (kind, points) in [(Kind::Minnow, 1), (Kind::Bream, 3), (Kind::Pike, 8)] {
        let mut state = empty();
        state.line = 300 * SUB;
        state.fish = vec![at_hook(&state, kind)];
        assert_eq!(tick(&mut state, &Inputs::default()), ["bite"]);
        assert_eq!(state.catch, Some(kind));
        state.fish.clear();
        tick(&mut state, &cranked(-9_000));
        pulled.push(300 * SUB - state.line);
        let mut heard = Vec::new();
        for _ in 0..60 {
            heard.extend(tick(&mut state, &cranked(-9_000)));
        }
        assert_eq!(heard.iter().filter(|kind| **kind == "land").count(), 1);
        assert_eq!((state.score, state.catch), (points, None));
    }
    assert_eq!(pulled, [15 * SUB, 15 * SUB * 3 / 4, 15 * SUB / 2]);
}

#[test]
fn a_jellyfish_takes_the_catch_and_holds_the_reel() {
    let mut state = empty();
    state.line = 300 * SUB;
    state.fish = vec![at_hook(&state, Kind::Jelly)];
    assert!(
        tick(&mut state, &Inputs::default()).is_empty(),
        "a bare hook is safe"
    );
    state.catch = Some(Kind::Pike);
    assert_eq!(tick(&mut state, &Inputs::default()), ["sting"]);
    assert_eq!(state.catch, None);
    let mut stuck = 0;
    while state.line == 300 * SUB {
        tick(&mut state, &cranked(-3_000));
        stuck += 1;
    }
    assert_eq!(stuck, dropline::STUNG + 1);
}

#[test]
fn a_game_ends_and_the_best_stays() {
    let mut state = empty();
    state.score = 9;
    let ticks = (1..).find(|_| tick(&mut state, &Inputs::default()).contains(&"end"));
    assert_eq!(ticks, Some(90 * 30 - 1));
    assert_eq!((state.phase, state.best), (Phase::Over, 9));
    tick(&mut state, &pressed(buttons::ACTION));
    assert_eq!(
        (state.phase, state.score, state.best),
        (Phase::Fishing, 0, 9)
    );
    assert_eq!(state.fish.len(), 16);
}

#[test]
fn fish_stay_at_their_depths_and_come_back() {
    let mut session = game();
    for _ in 0..2_000 {
        session.step(&Inputs::default());
        for fish in &session.state().fish {
            let [top, bottom] = fish.kind.depths().map(|depth| depth * SUB);
            assert!((top..=bottom).contains(&fish.y) && fish.x.abs() <= 440 * SUB);
        }
    }
    assert_eq!(session.state().fish.len(), 16);
}

#[test]
fn a_length_that_makes_no_game_is_refused() {
    for seconds in [0, 4, 601] {
        let error = DropLine::init(&Config { seconds }, 1).unwrap_err();
        assert!(error.to_string().contains("seconds"), "{error}");
    }
    let shipped: Config = serde_json::from_str(include_str!("../dropline.json")).unwrap();
    assert_eq!(shipped, Config::default());
}
