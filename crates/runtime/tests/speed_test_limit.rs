//! An offscreen speed test always ends: a game without one, or one that never says it is done, is an error.

use game::session::Session;
use game::{ConfigError, Game, Inputs, StateHasher, TickCtx};
use runtime::speed_test::SpeedTest;
use runtime::speed_test::headless::measure;

/// Starts its only section, and ends it at tick `END`, or never.
struct One<const END: u32>;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct Ticks(u32);

impl<const END: u32> Game for One<END> {
    const NAME: &'static str = "one";
    const TICK_RATE: u32 = 10;
    type Config = ();
    type State = Ticks;

    fn init(_: &(), _: u32) -> Result<Ticks, ConfigError> {
        Ok(Ticks(0))
    }

    fn tick(state: &mut Ticks, _: &Inputs, ctx: &mut TickCtx) {
        match state.0 {
            0 => ctx.speed_section(0),
            t if t == END => ctx.speed_done(),
            _ => {}
        }
        state.0 += 1;
    }

    fn hash(state: &Ticks, h: &mut StateHasher) {
        h.write_u32(state.0);
    }
}

const NEVER: u32 = u32::MAX;

/// The error, if any, and the ticks played.
fn outcome<const END: u32>(sections: &'static [&'static str]) -> (Option<String>, u64) {
    let mut session =
        Session::<One<END>>::from_json(serde_json::json!(null), 1, 10).expect("a session");
    let test = SpeedTest {
        sections,
        file: None,
    };
    let error = measure::<One<END>>(&mut session, test, [32, 32])
        .err()
        .map(|e| e.to_string());
    (error, u64::from(session.state().0))
}

#[test]
fn a_test_that_ends_is_reported() {
    assert_eq!(outcome::<100>(&["only"]), (None, 101));
}

#[test]
fn a_game_that_named_no_sections_is_not_played() {
    let (error, ticks) = outcome::<NEVER>(&[]);
    let error = error.expect("an error");
    assert!(error.contains("one has no speed test"), "{error}");
    assert_eq!(ticks, 0);
}

#[test]
fn a_test_that_never_ends_is_stopped() {
    let (error, ticks) = outcome::<NEVER>(&["only"]);
    let error = error.expect("an error");
    assert!(error.contains("speed_done"), "{error}");
    assert_eq!(ticks, 120 * 10, "two minutes of play for its one section");
}
