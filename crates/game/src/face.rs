//! Where the player looks, how closed their eyes are and how they hold their head, as recorded input. A host fills
//! [`Inputs::face`](crate::Inputs::face) only for a game that sets [`Game::FACE`](crate::Game::FACE), and it is `None`
//! wherever there is no face camera, no permission or no face in view, so a game must be playable without it.
//!
//! [`GazeAim`] turns the raw gaze into a place on the screen once the player has looked at a few known places, and
//! [`Blinks`] tells blinks and winks. A game keeps them in its state, where they save and hash with the rest.

use crate::{HashState, StateHasher};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The player's eyes and head for one tick, as the player sees the game, whichever way round the screen is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Face {
    /// Where the eyes' lines meet the plane of the screen, in tenths of a millimetre from the camera, x to the right
    /// and y up. It is steady but not true: put it through a [`GazeAim`] to get a place on the screen.
    pub gaze: [i16; 2],
    /// How closed the player's own left and right eyes are, from 0 to 100.
    pub closed: [u8; 2],
    /// How the head is turned, in tenths of a degree from facing the screen squarely: up, to the player's right, and
    /// leaning to the player's right.
    pub head: [i16; 3],
}

/// Turns raw gaze into a place on the screen, from ticks in which the player looked at a known place.
///
/// It holds sums, and finds the straight-line fit with the least squared error from them in whole numbers, so every
/// machine agrees on it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GazeAim {
    count: i64,
    /// Of x, y, x * x, x * y and y * y.
    gaze: [i64; 5],
    /// For each screen axis, of the target t, x * t and y * t.
    target: [[i64; 3]; 2],
}

impl GazeAim {
    /// More samples than this are ignored, which keeps the sums in range.
    pub const MOST: i64 = 4096;
    /// The least spread of the looks along each axis that says anything, in tenths of a millimetre.
    const SPREAD: i128 = 20;

    /// Takes in one tick of the player looking at `target`, in screen space.
    pub fn add(&mut self, face: Face, target: [i16; 2]) {
        if self.count >= Self::MOST {
            return;
        }
        let [x, y] = face.gaze.map(i64::from);
        self.count += 1;
        for (sum, v) in self.gaze.iter_mut().zip([x, y, x * x, x * y, y * y]) {
            *sum += v;
        }
        for (sums, t) in self.target.iter_mut().zip(target.map(i64::from)) {
            for (sum, v) in sums.iter_mut().zip([t, x * t, y * t]) {
                *sum += v;
            }
        }
    }

    /// Whether the samples say where the player looks: they need looks spread both across and up the screen.
    pub fn ready(&self) -> bool {
        self.fit().is_some()
    }

    /// Where the player looks, in screen space, which may be outside the screen; `None` until [`GazeAim::ready`].
    pub fn point(&self, face: Face) -> Option<[i16; 2]> {
        let (inverse, det) = self.fit()?;
        let [x, y] = face.gaze.map(i128::from);
        Some(self.target.map(|sums| {
            let sums = sums.map(i128::from);
            let part = |row: [i128; 3]| row[0] * sums[0] + row[1] * sums[1] + row[2] * sums[2];
            let top = part(inverse[0]) + part(inverse[1]) * x + part(inverse[2]) * y;
            let near = (2 * top + det).div_euclid(2 * det);
            near.clamp(i16::MIN.into(), i16::MAX.into()) as i16
        }))
    }

    /// The inverse of the normal equations' matrix times its determinant, and the determinant.
    fn fit(&self) -> Option<([[i128; 3]; 3], i128)> {
        let n = i128::from(self.count);
        let [x, y, xx, xy, yy] = self.gaze.map(i128::from);
        let (across, up, both) = (n * xx - x * x, n * yy - y * y, x * y - n * xy);
        let first = [xx * yy - xy * xy, xy * y - x * yy, x * xy - xx * y];
        let det = n * first[0] + x * first[1] + y * first[2];
        let least = (n * Self::SPREAD).pow(2);
        // `n * det` is `across * up - both * both`: small beside `across * up` when the looks lie on one line.
        let fits = n > 0 && across >= least && up >= least && 16 * n * det >= across * up;
        fits.then_some(([first, [first[1], up, both], [first[2], both, across]], det))
    }
}

impl HashState for GazeAim {
    fn hash(&self, h: &mut StateHasher) {
        h.write(&self.count);
        h.write(&self.gaze);
        h.write(&self.target);
    }
}

/// Which eyes a [`Blink`] closed, as the player's own left and right.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Eyes {
    Both,
    Left,
    Right,
}

/// Eyes that closed and opened again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Blink {
    pub eyes: Eyes,
    /// How many ticks they were closed. A blink nobody meant lasts about a fifth of a second.
    pub ticks: u16,
}

/// Tells blinks and winks, on the tick the eyes open again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Blinks {
    ticks: u16,
    /// How many of those ticks each eye was closed.
    shut: [u16; 2],
}

impl Blinks {
    /// An eye is closed from here up, and open again below `OPEN`, so one on the edge does not flicker.
    const CLOSED: u8 = 60;
    const OPEN: u8 = 40;

    /// One tick: the blink that ended on it. Losing sight of the face forgets a blink under way.
    pub fn step(&mut self, face: Option<Face>) -> Option<Blink> {
        let Some(face) = face else {
            *self = Blinks::default();
            return None;
        };
        let shut = face.closed.map(|closed| closed >= Self::CLOSED);
        if self.ticks == 0 && shut == [false; 2] {
            return None;
        }
        if face.closed.iter().any(|closed| *closed >= Self::OPEN) {
            self.ticks = self.ticks.saturating_add(1);
            for (count, shut) in self.shut.iter_mut().zip(shut) {
                *count = count.saturating_add(shut.into());
            }
            return None;
        }
        let Blinks { ticks, shut } = core::mem::take(self);
        // Eyes rarely shut on the very same tick, so a wink is one eye shut for over twice as long as the other.
        let [left, right] = shut.map(u32::from);
        let eyes = match () {
            () if left > 2 * right => Eyes::Left,
            () if right > 2 * left => Eyes::Right,
            () => Eyes::Both,
        };
        Some(Blink { eyes, ticks })
    }

    /// How many ticks the eyes have been closed, for a game that acts while they are.
    pub fn closed_ticks(&self) -> u16 {
        self.ticks
    }
}

impl HashState for Blinks {
    fn hash(&self, h: &mut StateHasher) {
        h.write(&self.ticks);
        h.write(&self.shut);
    }
}
