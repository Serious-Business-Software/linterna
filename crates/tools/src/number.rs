//! How a config stores a number and how a tool shows it (contract rules 3 and 4).

use crate::decimal::{Dec, Num, div_half_away, pow10};
use core::fmt;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The largest `scale`.
pub const MAX_SCALE: u32 = 1_000_000;
/// The largest whole number up to which an `f64` holds every whole number.
const MAX_FLOAT: i128 = (1 << 53) - 1;

/// How the config stores a number. The tool's author states it, because the config does not say.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Form {
    /// A JSON integer.
    Int,
    /// A JSON integer holding raw Q16.16, so 65536 is 1.
    FxRaw,
    /// A JSON string of decimal text, such as "1.5".
    FxText,
    /// Any JSON number.
    Float,
}

impl fmt::Display for Form {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Form::Int => "int",
            Form::FxRaw => "fx_raw",
            Form::FxText => "fx_text",
            Form::Float => "float",
        })
    }
}

/// Why a number, or a slider made of them, is refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NumberError {
    #[error("{0:?} is not a plain decimal such as \"0.25\"")]
    NotDecimal(String),
    #[error("has too many digits: at most 18 decimals and 36 digits in all")]
    TooManyDigits,
    #[error("is outside what `{0}` can store at this scale")]
    OutOfRange(Form),
    #[error("must be 1 to {MAX_SCALE}")]
    Scale,
}

/// A form and a scale: turns shown numbers into stored values and back. Shown is stored times the scale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Units {
    form: Form,
    scale: u32,
}

impl Units {
    pub fn new(form: Form, scale: u32) -> Result<Units, NumberError> {
        match scale {
            1..=MAX_SCALE => Ok(Units { form, scale }),
            _ => Err(NumberError::Scale),
        }
    }

    /// The value to store for a shown number, rounded once.
    pub fn store(&self, shown: &Dec) -> Result<Value, NumberError> {
        Ok(self.write(self.units(shown.num())?))
    }

    /// The stored number in the form's own resolution: 1, 1/65536 or a billionth.
    ///
    /// `fx_text` rounds toward zero, as `Fx::parse` does. Rounded half away from zero like the others, 0.3 would be
    /// stored as "0.30001", and a config that says "0.3" would be on no step.
    fn units(&self, shown: Num) -> Result<i128, NumberError> {
        let (per_one, places) = match self.form {
            Form::Int => (1, 0),
            Form::FxRaw | Form::FxText => (65536, 0),
            Form::Float => (1, 9),
        };
        let range = match self.form {
            Form::Int => i128::from(i64::MIN)..=i128::from(u64::MAX),
            Form::FxRaw => i128::from(i32::MIN)..=i128::from(i32::MAX),
            // `Fx::parse` takes no whole part above 32767, below zero either.
            Form::FxText => -i128::from(i32::MAX)..=i128::from(i32::MAX),
            Form::Float => -MAX_FLOAT * 1_000_000_000..=MAX_FLOAT * 1_000_000_000,
        };
        let e = shown.e + places;
        let num = pow10(e.max(0)).and_then(|ten| shown.m.checked_mul(per_one)?.checked_mul(ten));
        let den = pow10((-e).max(0)).and_then(|ten| ten.checked_mul(self.scale.into()));
        // Only a number far outside every range overflows: a `Dec` has at most 18 decimals.
        num.zip(den)
            .map(|(num, den)| match self.form {
                Form::FxText => num / den,
                _ => div_half_away(num, den),
            })
            .filter(|units| range.contains(units))
            .ok_or(NumberError::OutOfRange(self.form))
    }

    /// The JSON value for a stored number in range.
    fn write(&self, units: i128) -> Value {
        match self.form {
            Form::Int => i64::try_from(units).map_or_else(|_| (units as u64).into(), Value::from),
            Form::FxRaw => (units as i64).into(),
            Form::FxText => fx_text(units).into(),
            Form::Float => {
                let text = Num { m: units, e: -9 }.to_string();
                let value: f64 = text.parse().expect("a plain decimal");
                match value.fract() == 0.0 {
                    true => (value as i64).into(),
                    false => value.into(),
                }
            }
        }
    }
}

/// The shortest decimal `Fx::parse` reads as `raw`. It cuts toward zero, so that is the first multiple of a power of ten
/// at or past `raw / 65536`. Five places always hold one, being finer than 1/65536.
fn fx_text(raw: i128) -> String {
    let abs = raw.abs();
    let (m, places) = (0..=5)
        .map(|places| {
            let ten = 10i128.pow(places);
            ((abs * ten + 65535) / 65536, places)
        })
        .find(|(m, places)| m * 65536 / 10i128.pow(*places) == abs)
        .expect("five places are finer than 1/65536");
    let e = -(places as i32);
    let m = m * raw.signum();
    Num { m, e }.to_string()
}
