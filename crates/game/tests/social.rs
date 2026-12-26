//! `Social` is what a game's state knows of the player's platform: it asks with events, hears only numbers, and
//! forgets nothing a replay would need.

use game::net::NetInputs;
use game::social::{self, Asked, List, Screen, Social, SocialOutcome, SocialResult};
use game::{Inputs, Signal, SignalKind, StateHasher, TickCtx};

fn hear(state: &mut Social, kind: SignalKind, id: u32, value: i64) {
    state.update(&Inputs {
        signal: Some(Signal { kind, id, value }),
        ..Inputs::default()
    });
}

fn at(status: i64) -> Social {
    let mut state = Social::default();
    hear(&mut state, social::STATUS, 0, status);
    state
}

/// The requests `act` makes.
fn asked(
    state: &mut Social,
    act: impl Fn(&mut Social, &mut TickCtx),
) -> Vec<(&'static str, u32, i32)> {
    let mut ctx = TickCtx::new(1, 0);
    act(state, &mut ctx);
    let events = ctx.events().iter();
    events.map(|e| (e.kind, e.id, e.value)).collect()
}

fn hash(state: &Social) -> impl PartialEq + std::fmt::Debug + use<> {
    let mut h = StateHasher::new();
    state.hash_into(&mut h);
    h.finish()
}

#[test]
fn a_game_that_never_hears_of_a_platform_has_none_and_asks_nothing() {
    let mut state = Social::default();
    state.update(&Inputs::default());
    assert!(!state.ready() && !state.available() && !state.signed_in() && !state.covered());
    let all = |s: &mut Social, ctx: &mut TickCtx| {
        s.sign_in(ctx);
        s.show(ctx, Screen::Boards);
        s.load(ctx, List::Top(0));
    };
    assert_eq!(asked(&mut state, all), []);
    assert_eq!(asked(&mut at(3), all), [], "unavailable");
    assert!(at(3).ready());
}

#[test]
fn signing_in_is_asked_once_and_ends_with_an_answer() {
    let mut state = at(1);
    assert!(state.available() && !state.signed_in());
    let ask = |s: &mut Social, ctx: &mut TickCtx| s.sign_in(ctx);
    assert_eq!(asked(&mut state, ask), [(social::SIGN_IN, 0, 0)]);
    assert!(state.busy());
    assert_eq!(asked(&mut state, ask), []);
    hear(&mut state, social::BUSY, 0, 0);
    hear(&mut state, social::STATUS, 0, 2);
    hear(&mut state, social::RESULT, 1, SocialOutcome::Done.code());
    let (asked_for, outcome) = (Asked::SignIn, SocialOutcome::Done);
    assert_eq!(
        state.result(),
        Some(SocialResult {
            asked: asked_for,
            outcome
        })
    );
    assert!(state.signed_in() && !state.busy());
    state.update(&Inputs::default());
    assert_eq!(state.result(), None);
    assert_eq!(asked(&mut state, ask), [], "already signed in");
}

#[test]
fn screens_and_lists_say_which_table() {
    for screen in [
        Screen::Boards,
        Screen::Board(7),
        Screen::Achievements,
        Screen::Friends,
    ] {
        let (table, code) = screen.code();
        assert_eq!(Screen::from_code(table, code), Some(screen));
        let show = |s: &mut Social, ctx: &mut TickCtx| s.show(ctx, screen);
        assert_eq!(asked(&mut at(2), show), [(social::SHOW, table, code)]);
        assert_eq!(asked(&mut at(1), show), [], "signed out");
    }
    for list in [
        List::Top(3),
        List::Around(3),
        List::Friends(3),
        List::FriendList,
    ] {
        let (table, code) = list.code();
        assert_eq!(List::from_code(table, code), Some(list));
        let load = |s: &mut Social, ctx: &mut TickCtx| {
            s.load(ctx, list);
            s.load(ctx, list);
        };
        assert_eq!(asked(&mut at(2), load), [(social::LOAD, table, code)]);
    }
    assert_eq!(Screen::from_code(0, 5), None, "kept free for challenges");
    assert_eq!(List::from_code(0, 0), None);
}

#[test]
fn a_screen_over_the_game_and_the_rows_of_a_list_are_state() {
    let mut state = at(2);
    hear(&mut state, social::COVERED, 0, 1);
    assert!(state.covered());
    let show = |s: &mut Social, ctx: &mut TickCtx| s.show(ctx, Screen::Boards);
    assert_eq!(asked(&mut state, show), [], "one is up already");
    hear(&mut state, social::COVERED, 0, 0);
    hear(&mut state, social::ROWS, 0, 25);
    assert_eq!((state.rows(), state.you()), (25, None));
    hear(&mut state, social::YOU, 0, 13);
    assert_eq!(state.you(), Some(12));
    assert!(!state.covered());
}

#[test]
fn an_online_match_has_no_platform() {
    let mut state = at(2);
    let inputs = Inputs {
        net: Some(NetInputs::default()),
        ..Inputs::default()
    };
    state.update(&inputs);
    assert!(!state.available() && !state.signed_in());
}

#[test]
fn everything_a_game_can_read_is_saved_and_hashed() {
    let signals = [
        (social::STATUS, 0, 2),
        (social::BUSY, 0, 1),
        (social::COVERED, 0, 1),
        (social::ROWS, 0, 4),
        (social::YOU, 0, 2),
        (social::RESULT, 3, SocialOutcome::Denied.code()),
    ];
    let mut state = Social::default();
    let mut seen = vec![hash(&state)];
    for (kind, id, value) in signals {
        hear(&mut state, kind, id, value);
        let now = hash(&state);
        assert!(!seen.contains(&now), "{value} changed nothing");
        seen.push(now);
        let text = serde_json::to_string(&state).unwrap();
        assert_eq!(serde_json::from_str::<Social>(&text).unwrap(), state);
    }
}

#[test]
fn outcomes_keep_their_numbers() {
    let named = [
        (SocialOutcome::Done, 1),
        (SocialOutcome::Cancelled, 2),
        (SocialOutcome::Denied, 3),
        (SocialOutcome::InSettings, 4),
        (SocialOutcome::Failed, 5),
        (SocialOutcome::Unavailable, 6),
    ];
    for (outcome, code) in named {
        assert_eq!(outcome.code(), code);
        assert_eq!(SocialOutcome::from_code(code), Some(outcome));
    }
    assert_eq!(SocialOutcome::from_code(0), None);
    assert_eq!(SocialOutcome::from_code(7), None);
}
