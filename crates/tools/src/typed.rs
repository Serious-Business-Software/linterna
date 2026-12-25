//! What a number block stores for a typed number and for a step (contract rules 3 to 6).

use crate::decimal::Num;
use crate::{Block, Dec, NumberError};
use serde_json::Value;

impl Block {
    /// The value to store for a typed number, in shown units. It must be inside the block's `min` and `max`, but need not
    /// be on a slider's step. `.5` and `1.` are fine.
    pub fn typed(&self, text: &str) -> Result<Value, NumberError> {
        let not_decimal = || NumberError::NotDecimal(text.into());
        let trimmed = text.trim();
        let (sign, digits) = match trimmed.strip_prefix('-') {
            Some(digits) => ("-", digits),
            None => ("", trimmed),
        };
        let zero = if digits.starts_with('.') { "0" } else { "" };
        let digits = digits.strip_suffix('.').unwrap_or(digits);
        let shown = Dec::new(&format!("{sign}{zero}{digits}")).map_err(|e| match e {
            NumberError::NotDecimal(_) => not_decimal(),
            e => e,
        })?;
        let units = self.units().ok_or_else(not_decimal)?;
        let [min, max, _] = self.numbers();
        match (min, max) {
            (Some(min), _) if shown.num() < min.num() => Err(NumberError::TooLow(min.clone())),
            (_, Some(max)) if shown.num() > max.num() => Err(NumberError::TooHigh(max.clone())),
            _ => units.store(&shown),
        }
    }

    /// The value `by` of the block's steps from a stored one, no further than its bounds. It counts from the number shown,
    /// so rounding never adds up. `None` without a step, or when nothing changes.
    pub fn stepped(&self, stored: &Value, by: i32) -> Option<Value> {
        let ([min, max, step], units) = (self.numbers(), self.units()?);
        let (from, step) = (Num::parse(&units.show(stored).ok()?)?, step?.num());
        let e = from.e.min(step.e);
        let m = step.at(e)?.checked_mul(by.into())?;
        let to = Num {
            m: from.at(e)?.checked_add(m)?,
            e,
        };
        let to = min.map_or(to, |min| to.max(min.num()));
        let to = max.map_or(to, |max| to.min(max.num()));
        let value = units.write(units.units(to).ok()?);
        (!self.same(stored, &value)).then_some(value)
    }

    /// A slider's or number's `min`, `max` and `step`.
    fn numbers(&self) -> [Option<&Dec>; 3] {
        match self {
            Block::Slider { min, max, step, .. } => [Some(min), Some(max), Some(step)],
            Block::Number { min, max, step, .. } => [min.as_ref(), max.as_ref(), step.as_ref()],
            _ => [None; 3],
        }
    }
}
