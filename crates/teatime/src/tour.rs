//! A scripted playthrough: the inputs a patient player gives, from the first line to the end card. It reads every
//! line to its end and pauses before moving on, walks to the parlour, takes the tin and walks home. The inputs are
//! worked out by playing the scene, so they always fit it; `teatime-tour` saves them as a replay for clips.

use crate::{Room, TIN_REACH, TIN_X, Teatime, TeatimeConfig};
use linterna::game::replay::GameReplay;
use linterna::game::session::Session;
use linterna::prelude::*;

/// Ticks a finished line stays before the tour presses Action.
pub const READ_TICKS: u32 = 90;
/// Ticks the tour stands still on arriving in a room.
pub const LOOK_TICKS: u32 = 30;
/// Ticks the end card shows before the tour stops.
pub const END_TICKS: u32 = 150;
/// The tour gives up (a bug) after two minutes.
pub const MAX_TICKS: u32 = 120 * 60;
/// The seed the tour is recorded with.
pub const SEED: u32 = 1;

fn input(axis: i8, action: bool) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].axis = [axis, 0];
    inputs.players[0].buttons = if action { buttons::ACTION } else { 0 };
    inputs
}

/// What the tour waits on: it changes when a line starts or finishes, a room or transition changes, the tin is
/// taken or the scene ends.
fn phase(s: &Session<Teatime>) -> (Room, Option<u8>, bool, bool, bool, bool) {
    let state = s.state();
    let done = state
        .line()
        .is_some_and(|l| state.writer.done(l.text, Teatime::TICK_RATE));
    let talk = state.talk.first().copied();
    (
        state.room,
        talk,
        done,
        state.transition.is_some(),
        state.has_tin,
        state.ended,
    )
}

/// The tour played in a session from the default config; `session.record()` is its replay.
pub fn session() -> Session<Teatime> {
    let mut s = Session::<Teatime>::new(TeatimeConfig::default(), SEED, Teatime::TICK_RATE)
        .expect("the default config is valid");
    let mut waited = 0;
    loop {
        assert!(s.tick_index() < MAX_TICKS, "the tour did not reach the end");
        let before = phase(&s);
        let state = s.state();
        let next = if state.ended {
            if waited >= END_TICKS {
                return s;
            }
            input(0, false)
        } else if state.line().is_some() {
            // `before.2`: the line has finished typing.
            input(
                0,
                before.2 && waited >= READ_TICKS && state.transition.is_none(),
            )
        } else if state.transition.is_some() || waited < LOOK_TICKS {
            input(0, false)
        } else {
            match (state.room, state.has_tin) {
                (Room::Parlour, false) if state.x >= TIN_X - TIN_REACH + Fx::from_int(8) => {
                    input(0, true)
                }
                (Room::Parlour, true) => input(-1, false),
                _ => input(1, false),
            }
        };
        s.step(&next);
        waited = if phase(&s) == before { waited + 1 } else { 0 };
    }
}

/// The tour's inputs, one per tick.
pub fn inputs() -> Vec<Inputs> {
    session().record().inputs
}

/// The tour's replay, as `replays/tour.json` holds it.
pub fn replay() -> GameReplay {
    session().record()
}
