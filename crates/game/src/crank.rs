//! A crank on the side of a handheld, as recorded input. A host fills [`Inputs::crank`](crate::Inputs::crank) only for
//! a game that sets [`Game::CRANK`](crate::Game::CRANK), and it is `None` wherever there is no crank, so a game must
//! be playable without it, by the direction buttons for example.
//!
//! [`Notches`] turns the crank into whole clicks. A game keeps one in its state, where it saves and hashes with the
//! rest.

use crate::{HashState, StateHasher};
use fixed::{Angle, Fx, Vec2Fx};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The crank for one tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Crank {
    /// Where the handle is, in hundredths of a degree from 0 to 35999: 0 is straight up, and it grows clockwise.
    pub angle: u16,
    /// How far it turned since the last tick, in hundredths of a degree, clockwise positive.
    pub change: i16,
    /// Folded away in the case. The angle then stays as it was, and the change is 0.
    pub docked: bool,
}

impl Crank {
    /// Hundredths of a degree in one turn.
    pub const TURN: u16 = 36000;

    /// Where the handle is, in degrees from 0 up to 360, clockwise from straight up.
    pub fn degrees(self) -> Fx {
        Fx::ratio(i32::from(self.angle), 100)
    }

    /// How far it turned since the last tick, in degrees, clockwise positive.
    pub fn turned(self) -> Fx {
        Fx::ratio(i32::from(self.change), 100)
    }

    /// The way the handle points, as the engine measures angles: counterclockwise from pointing right.
    pub fn facing(self) -> Angle {
        let turn = u64::from(self.angle % Self::TURN) << 32;
        let half = u64::from(Self::TURN / 2);
        let clockwise = Angle::from_bits(((turn + half) / u64::from(Self::TURN)) as u32);
        Angle::QUARTER_TURN.wrapping_sub(clockwise)
    }

    /// A step of length 1 the way the handle points, with y up.
    pub fn direction(self) -> Vec2Fx {
        self.facing().to_vec()
    }

    /// One recorded form: an angle inside one turn, and no change while docked.
    pub fn canonical(self) -> Crank {
        Crank {
            angle: self.angle % Self::TURN,
            change: if self.docked { 0 } else { self.change },
            docked: self.docked,
        }
    }
}

/// Counts the crank in whole notches, as a ratchet does, and keeps the part of a notch left over for later ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Notches {
    per_turn: u16,
    /// What is left over: hundredths of a degree times `per_turn`, always less than one turn's worth.
    rest: i32,
}

impl Notches {
    /// `per_turn` notches in one turn, from 1 to 360.
    pub const fn new(per_turn: u16) -> Notches {
        let per_turn = match per_turn {
            0 => 1,
            1..=360 => per_turn,
            _ => 360,
        };
        Notches { per_turn, rest: 0 }
    }

    /// One tick: how many notches it passed, clockwise positive. Wobbling on the edge of a notch passes it once.
    pub fn step(&mut self, crank: Option<Crank>) -> i32 {
        let change = crank.map_or(0, |c| i32::from(c.canonical().change));
        self.rest += change * i32::from(self.per_turn);
        let turn = i32::from(Crank::TURN);
        let passed = self.rest / turn;
        self.rest -= passed * turn;
        passed
    }
}

impl HashState for Crank {
    fn hash(&self, h: &mut StateHasher) {
        h.write(&self.angle);
        h.write(&self.change);
        h.write(&self.docked);
    }
}

impl HashState for Notches {
    fn hash(&self, h: &mut StateHasher) {
        h.write(&self.per_turn);
        h.write(&self.rest);
    }
}
