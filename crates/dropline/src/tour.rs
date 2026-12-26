//! A game played by a script, for a replay whose hashes every build has to repeat, and for pictures. It only looks at
//! the state: it lowers the hook to the depth of a fish, waits for it, reels in, and keeps away from jellyfish.

use crate::{Config, DropLine, Kind, Phase, SUB, State};
use handheld::prelude::*;

/// What the tour is recorded with.
pub const SEED: u32 = 7;
pub const CONFIG: Config = Config { seconds: 40 };

/// The next inputs of a patient angler whose crank points at `angle`.
pub fn inputs(state: &State, angle: &mut i32) -> Inputs {
    let mut inputs = Inputs::default();
    let player = &mut inputs.players[0];
    if state.phase != Phase::Fishing {
        player.buttons = if state.now % 60 == 45 {
            buttons::ACTION
        } else {
            0
        };
    }
    // Each catch goes deeper than the one before.
    let want = match state.score {
        0 => Kind::Minnow,
        1..=3 => Kind::Bream,
        _ => Kind::Pike,
    };
    let near = |kind: Kind| {
        let fish = state.fish.iter().filter(move |fish| fish.kind == kind);
        fish.min_by_key(|fish| (fish.x - state.hook).abs())
    };
    let aim = match (state.catch, near(want)) {
        (Some(_), _) => 0,
        (None, Some(fish)) => fish.y,
        (None, None) => state.line,
    };
    // Six hundred degrees a second at most, eased at the end.
    let change = ((aim - state.line) * 3).clamp(-2_000, 2_000);
    let change = if state.phase == Phase::Fishing {
        change
    } else {
        0
    };
    let above = |fish: &&crate::Fish| fish.kind == Kind::Jelly && fish.y < state.line;
    let jelly = (state.fish.iter().filter(above)).max_by_key(|fish| fish.y);
    if let Some(jelly) = jelly.filter(|_| state.catch.is_some()) {
        let away = jelly.x - state.hook;
        if away.abs() < 60 * SUB {
            player.axis[0] = if away > 0 { -1 } else { 1 };
        }
    }
    *angle = (*angle + change).rem_euclid(Crank::TURN.into());
    inputs.crank = Some(Crank {
        angle: *angle as u16,
        change: change as i16,
        docked: false,
    });
    inputs
}

/// The whole tour, from the title to the end of the game and a little more.
pub fn session() -> Session<DropLine> {
    let mut session = Session::new(CONFIG, SEED, DropLine::TICK_RATE).expect("a valid config");
    let mut angle = 0;
    for _ in 0..(CONFIG.seconds + 3) * DropLine::TICK_RATE {
        let next = inputs(session.state(), &mut angle);
        session.step(&next);
    }
    session
}
