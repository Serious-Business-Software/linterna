//! A slider's steps (contract rules 3 and 5).

use crate::decimal::{Dec, Num};
use crate::number::{NumberError, SHOWN_PLACES, Units};
use serde_json::Value;

/// The most steps a slider may have.
pub const MAX_STEPS: u32 = 10_000;
/// The first whole number of more than the fifteen digits every `f64` keeps.
const DIGITS: i128 = 1_000_000_000_000_000;

/// A slider's steps, numbered from 0 at `min`. The step number, not the value, is the slider's position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Steps {
    units: Units,
    /// `min` and `step` in units of `10^e`.
    min: i128,
    step: i128,
    e: i32,
    last: u32,
}

impl Steps {
    /// Checks a slider and numbers its steps, trying each, so keep the result rather than making it every frame. An
    /// error names the field at fault: `min`, `max` or `step`. When `step` does not divide the range, the last step is
    /// the last one that is not past `max`.
    pub fn new(
        units: Units,
        min: &Dec,
        max: &Dec,
        step: &Dec,
    ) -> Result<Steps, (&'static str, NumberError)> {
        units.check(Some(min), Some(max), Some(step))?;
        let (min, max, step) = (min.num(), max.num(), step.num());
        let e = min.e.min(max.e).min(step.e);
        let at = |field, n: Num| n.at(e).ok_or((field, NumberError::TooManyDigits));
        let (min, max, step) = (at("min", min)?, at("max", max)?, at("step", step)?);
        // Each bound fits, but the range between them may not.
        let count = max.checked_sub(min).map(|range| range / step);
        let last = match count.and_then(|n| u32::try_from(n).ok()) {
            Some(0) => return Err(("step", NumberError::StepTooLarge)),
            Some(n) if n <= MAX_STEPS => n,
            _ => return Err(("step", NumberError::TooManySteps)),
        };
        let steps = Steps {
            units,
            min,
            step,
            e,
            last,
        };
        // Steps over two of the smallest differences long store different values however they round, and so do fifteen
        // digits in a `float`. Trying thousands of them would hold up the frame a tool opens in.
        let ends = [steps.stored(0), steps.stored(last)];
        if ends[1] - ends[0] > 2 * i128::from(last) && ends.iter().all(|v| v.abs() < DIGITS) {
            return Ok(steps);
        }
        let mut below = steps.key(0);
        for k in 1..=last {
            let above = steps.key(k);
            if above == below {
                let (below, above) = (steps.text(k - 1), steps.text(k));
                return Err(("step", NumberError::SameValue { below, above }));
            }
            below = above;
        }
        Ok(steps)
    }

    /// The number of the last step, 1 to [`MAX_STEPS`].
    pub fn last(&self) -> u32 {
        self.last
    }

    /// Step `k`'s own decimal text. A `k` past the last step is the last one.
    pub fn text(&self, k: u32) -> String {
        self.num(k).to_string()
    }

    /// The value step `k` stores. A `k` past the last step is the last one.
    pub fn value(&self, k: u32) -> Value {
        self.units.write(self.stored(k))
    }

    /// The step that stores exactly this value, or `None` for a value between steps or outside them.
    pub fn step_of(&self, stored: &Value) -> Result<Option<u32>, NumberError> {
        let (k, on) = self.find(stored)?;
        Ok(on.then_some(k))
    }

    /// Where the slider's knob is for a stored value: its step, or the next one up, or the last one.
    pub fn position(&self, stored: &Value) -> u32 {
        self.find(stored).map_or(0, |(k, _)| k.min(self.last))
    }

    /// The step `by` steps from a stored value, no further than the ends. From between two steps, the
    /// first is to the step at that end of the gap. `None` when there is none in that direction.
    pub fn stepped(&self, stored: &Value, by: i32) -> Option<u32> {
        let (k, on) = self.find(stored).ok()?;
        let to = i64::from(k) + i64::from(by) - i64::from(!on && by > 0);
        let last = i64::from(self.last);
        let to = match by > 0 {
            true if i64::from(k) + i64::from(on) > last => return None,
            true => to.min(last),
            false if k == 0 => return None,
            false => to.max(0),
        };
        u32::try_from(to).ok()
    }

    /// The first step that stores this value or a higher one, one past the last if there is none, and whether it stores
    /// this very value.
    fn find(&self, stored: &Value) -> Result<(u32, bool), NumberError> {
        let key = self.units.read(stored)?.key;
        // Stored values rise with the step number.
        let (mut low, mut high) = (0, self.last + 1);
        while low < high {
            let middle = (low + high) / 2;
            match self.key(middle) < key {
                true => low = middle + 1,
                false => high = middle,
            }
        }
        Ok((low, low <= self.last && self.key(low) == key))
    }

    /// The text for a stored value: its step's own text, or six decimals when it is on no step.
    pub fn show(&self, stored: &Value) -> Result<String, NumberError> {
        match self.step_of(stored)? {
            Some(k) => Ok(self.text(k)),
            None => {
                let shown = self.units.shown(&self.units.read(stored)?);
                Ok(shown.round(SHOWN_PLACES).to_string())
            }
        }
    }

    fn num(&self, k: u32) -> Num {
        let k = i128::from(k.min(self.last));
        let (m, e) = (self.min + self.step * k, self.e);
        Num { m, e }
    }

    fn stored(&self, k: u32) -> i128 {
        let units = self.units.units(self.num(k));
        units.expect("between min and max, which are in range")
    }

    fn key(&self, k: u32) -> Num {
        self.units.key(self.stored(k))
    }
}
