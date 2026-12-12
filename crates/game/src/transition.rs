//! Scene transitions (QW-5): a fade, a wipe or an iris that covers the screen, holds while the game swaps scenes, and
//! uncovers it, timed in sim ticks so replays and captures show it exactly.
//!
//! A game keeps a [`ScreenTransition`] in its state and a tick count `now`, the number of ticks run, which it bumps
//! at the end of `tick` and passes unchanged to every method here. In `tick` it swaps scenes when
//! [`ScreenTransition::swap_due`] and drops the transition once [`ScreenTransition::done`]; in `Game::render` it adds
//! [`ScreenTransition::post`] last in `PostStage::Final`, so the cover reaches the letterbox bars and hides the UI too.

use crate::draw::Rgba;
use crate::render::{PostPass, TransitionShape};
use crate::{HashState, StateHasher};
use fixed::Fx;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Ticks the screen stays fully covered after the swap tick unless [`ScreenTransition::hold`] says otherwise: with
/// the swap tick itself that is three covered ticks, so a covered frame shows even when a slow frame runs two ticks.
pub const HOLD: u32 = 2;

/// The centre of the 1280 by 720 virtual screen, where an iris closes unless [`ScreenTransition::center`] moves it.
pub const SCREEN_CENTER: [i16; 2] = [640, 360];

/// A cover that rises over `half` ticks from `start`, stays whole for `hold` more ticks after the swap tick, and falls
/// over `half` ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ScreenTransition {
    pub shape: TransitionShape,
    /// The cover's colour; its alpha scales the cover, so below 255 the swap shows through.
    pub color: Rgba,
    /// The iris centre in virtual screen pixels.
    pub center: [i16; 2],
    /// The tick the cover starts rising.
    pub start: u32,
    /// Ticks to cover and ticks to uncover, at least 1.
    pub half: u32,
    /// Ticks the screen stays covered after the swap tick.
    pub hold: u32,
}

impl ScreenTransition {
    /// A transition starting at tick `start` that covers over `half` ticks (at least 1), holding for [`HOLD`] ticks
    /// at the centre of the screen.
    pub fn new(shape: TransitionShape, color: Rgba, start: u32, half: u32) -> ScreenTransition {
        ScreenTransition {
            shape,
            color,
            center: SCREEN_CENTER,
            start,
            half: half.max(1),
            hold: HOLD,
        }
    }

    /// The same transition holding the cover for `ticks` after the swap tick.
    pub fn hold(self, ticks: u32) -> ScreenTransition {
        ScreenTransition {
            hold: ticks,
            ..self
        }
    }

    /// The same transition with its iris centred on `center` virtual screen pixels.
    pub fn center(self, center: [i16; 2]) -> ScreenTransition {
        ScreenTransition { center, ..self }
    }

    /// The tick the screen is first fully covered, when the game swaps scenes.
    pub fn swap_tick(&self) -> u32 {
        self.start.saturating_add(self.half)
    }

    /// The last tick the screen is fully covered.
    fn last_covered(&self) -> u32 {
        self.swap_tick().saturating_add(self.hold)
    }

    /// The tick the cover is gone again.
    pub fn end_tick(&self) -> u32 {
        self.last_covered().saturating_add(self.half)
    }

    /// How much of the screen is covered at tick `now`, 0 to 1: 0 before `start`, rising to 1 at the swap tick,
    /// 1 through the hold, falling to 0 at the end and 0 after.
    pub fn coverage(&self, now: u32) -> Fx {
        // n / half with n below half, in 64 bits so any u32 tick count works.
        let part = |n: u32| Fx(((i64::from(n) << 16) / i64::from(self.half)) as i32);
        if now < self.start || now >= self.end_tick() {
            Fx::ZERO
        } else if now < self.swap_tick() {
            part(now - self.start)
        } else if now <= self.last_covered() {
            Fx::ONE
        } else {
            part(self.end_tick() - now)
        }
    }

    /// True on exactly one tick, the first fully covered one: swap scenes now.
    pub fn swap_due(&self, now: u32) -> bool {
        now == self.swap_tick()
    }

    /// True from the tick the cover is gone: drop the transition.
    pub fn done(&self, now: u32) -> bool {
        now >= self.end_tick()
    }

    /// The post pass for tick `now`, to add last in `PostStage::Final`; `None` while nothing is covered.
    pub fn post(&self, now: u32) -> Option<PostPass> {
        let coverage = self.coverage(now);
        (coverage > Fx::ZERO).then_some(PostPass::Transition {
            shape: self.shape,
            coverage,
            center: self.center,
            color: self.color,
        })
    }
}

impl HashState for ScreenTransition {
    fn hash(&self, h: &mut StateHasher) {
        let shape: u32 = match self.shape {
            TransitionShape::Fade => 0,
            TransitionShape::Wipe(from) => 1 + from as u32,
            TransitionShape::Iris => 5,
        };
        h.write(&shape);
        let c = self.color;
        h.write(&u32::from_le_bytes([c.r, c.g, c.b, c.a]));
        h.write(&self.center[0]);
        h.write(&self.center[1]);
        h.write(&self.start);
        h.write(&self.half);
        h.write(&self.hold);
    }
}
