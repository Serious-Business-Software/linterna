//! Hit stop and slow motion: game feel that runs on whole ticks, so replays and seeks see the same thing.

use crate::{HashState, StateHasher};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Decides, tick by tick, whether a game's own update runs: not at all during a hit stop, and only some ticks
/// during slow motion.
///
/// Keep one in the game's state, call [`TimeScale::tick`] once at the start of each tick and run the update only
/// when it returns true. Save and hash it with the rest of the state. It counts ticks, never time, so the same
/// inputs give the same frozen and slowed ticks in a live run, a replay and a seek. The session keeps ticking and
/// the runner keeps drawing during both: a frozen state simply draws the same frame again.
///
/// The rules when calls overlap:
///
/// - A hit stop extends, never stacks: the freeze lasts the longer of what is left and the new length.
/// - A new slow motion replaces the current one, ratio and length.
/// - A hit stop pauses everything, slow motion included: its ticks do not count down while frozen.
///
/// ```
/// use game::TimeScale;
///
/// let mut time = TimeScale::default();
/// time.hit_stop(2);
/// let runs: Vec<bool> = (0..3).map(|_| time.tick()).collect();
/// assert_eq!(runs, [false, false, true]);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TimeScale {
    /// Frozen ticks left.
    freeze: u32,
    /// Slowed ticks left.
    slow_left: u32,
    /// Slow motion runs `updates` of every `per` ticks.
    updates: u32,
    per: u32,
    /// Spreads the slowed updates evenly: adds `updates` each slowed tick and runs when it reaches `per`.
    carry: u32,
    /// Updates run so far.
    ran: u64,
}

impl TimeScale {
    /// Freezes the game's update for the next `ticks` ticks, or for what is left of the current hit stop if that
    /// is longer. Zero changes nothing.
    pub fn hit_stop(&mut self, ticks: u32) {
        self.freeze = self.freeze.max(ticks);
    }

    /// For the next `ticks` unfrozen ticks, runs the update on `updates` of every `per` ticks, spread evenly and
    /// starting with a run: `(1, 3)` is a third speed, `(2, 3)` two thirds. Replaces any current slow motion. A
    /// ratio of one or more, zero updates or zero ticks ends slow motion instead.
    pub fn slow_motion(&mut self, updates: u32, per: u32, ticks: u32) {
        if updates == 0 || updates >= per || ticks == 0 {
            self.slow_left = 0;
            self.updates = 0;
            self.per = 0;
            self.carry = 0;
            return;
        }
        self.slow_left = ticks;
        self.updates = updates;
        self.per = per;
        self.carry = per - updates;
    }

    /// Slow motion that runs the update on every `k`-th tick, the first included: `slow_motion(1, k, ticks)`.
    pub fn slow_every(&mut self, k: u32, ticks: u32) {
        self.slow_motion(1, k, ticks);
    }

    /// Ends any hit stop and slow motion; the next tick runs.
    pub fn resume(&mut self) {
        self.freeze = 0;
        self.slow_motion(0, 0, 0);
    }

    /// Moves on one tick and says whether the game's update runs on it. Call it once per tick, first.
    pub fn tick(&mut self) -> bool {
        let run = if self.freeze > 0 {
            self.freeze -= 1;
            false
        } else if self.slow_left > 0 {
            self.slow_left -= 1;
            self.carry += self.updates;
            let run = self.carry >= self.per;
            if run {
                self.carry -= self.per;
            }
            if self.slow_left == 0 {
                self.slow_motion(0, 0, 0);
            }
            run
        } else {
            true
        };
        self.ran += u64::from(run);
        run
    }

    /// Whether the next tick is frozen.
    pub fn frozen(&self) -> bool {
        self.freeze > 0
    }

    /// Frozen ticks left.
    pub fn hit_stop_left(&self) -> u32 {
        self.freeze
    }

    /// Slowed ticks left, not counting any hit stop before them.
    pub fn slow_motion_left(&self) -> u32 {
        self.slow_left
    }

    /// How many ticks the update has run: the game's own clock, which stops in a hit stop and slows in slow
    /// motion. Time animations and tweens by it to have them freeze and slow too.
    pub fn updates(&self) -> u64 {
        self.ran
    }

    /// Writes every field.
    pub fn hash_into(&self, h: &mut StateHasher) {
        for v in [
            self.freeze,
            self.slow_left,
            self.updates,
            self.per,
            self.carry,
        ] {
            h.write_u32(v);
        }
        h.write_u32(self.ran as u32);
        h.write_u32((self.ran >> 32) as u32);
    }
}

impl HashState for TimeScale {
    fn hash(&self, h: &mut StateHasher) {
        self.hash_into(h);
    }
}
