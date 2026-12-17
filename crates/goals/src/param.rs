//! Parameters the tuner may change: config values on integer grids (rule 3).

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A config value the tuner may change: a grid from `min` to `max` in steps of `step` (rule 3).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParamSpec {
    pub pointer: String,
    pub kind: ParamKind,
    /// How an `Fx` parameter is written in the game's config; required for `fx`, refused for `int`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoding: Option<Encoding>,
    pub min: String,
    pub max: String,
    pub step: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParamKind {
    Int,
    Fx,
}

/// `raw`: the `Fx` raw `i32` (as `serde_fx`); `decimal`: a decimal string such as `"1.25"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Encoding {
    Raw,
    Decimal,
}

/// One assignment of parameter values: per parameter, a grid position, or `None` to keep the base config's value.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Candidate {
    pub positions: Vec<Option<u32>>,
}

impl Candidate {
    /// The base config: every parameter at its base value.
    pub fn base(params: usize) -> Candidate {
        Candidate {
            positions: vec![None; params],
        }
    }

    /// The `(pointer, value)` pairs this candidate writes into the base config, in parameter order.
    pub fn overrides(&self, params: &[ParamSpec]) -> Result<Vec<(String, Value)>, String> {
        let mut out = Vec::new();
        for (param, position) in params.iter().zip(&self.positions) {
            if let Some(i) = position {
                let grid = param.grid()?;
                if *i >= grid.len() {
                    return Err(format!(
                        "{}: grid position {i} is past the end",
                        param.pointer
                    ));
                }
                out.push((param.pointer.clone(), grid.value(*i)));
            }
        }
        Ok(out)
    }
}

/// A parameter's values, `min + i * step` in scaled-decimal integers (`places` decimal places).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    kind: ParamKind,
    encoding: Option<Encoding>,
    min: i64,
    step: i64,
    len: u32,
    places: u32,
}

/// The most values one parameter's grid may have (rule 2).
pub const MAX_GRID: u32 = 4096;

impl ParamSpec {
    /// The parameter's grid, or why it is not one (an empty range, a range that is not a whole number of steps, more
    /// than 4096 values, or numbers that do not fit the kind).
    pub fn grid(&self) -> Result<Grid, String> {
        let read = |s: &str| decimal(s).map_err(|e| format!("{}: {e}", self.pointer));
        let (min, pmin) = read(&self.min)?;
        let (max, pmax) = read(&self.max)?;
        let (step, pstep) = read(&self.step)?;
        let places = pmin.max(pmax).max(pstep);
        if self.kind == ParamKind::Int && places > 0 {
            return Err(format!("{}: an int parameter takes integers", self.pointer));
        }
        let scale = |v: i64, p: u32| {
            v.checked_mul(10i64.pow(places - p))
                .ok_or_else(|| format!("{}: {v} is too large", self.pointer))
        };
        let (min, max, step) = (scale(min, pmin)?, scale(max, pmax)?, scale(step, pstep)?);
        if step <= 0 || max < min {
            return Err(format!(
                "{}: the range is empty (step must be positive and max at least min)",
                self.pointer
            ));
        }
        let fx_limit = 32768 * 10i64.pow(places);
        if self.kind == ParamKind::Fx && (min <= -fx_limit || max >= fx_limit) {
            return Err(format!(
                "{}: an fx parameter lies between -32767 and 32767",
                self.pointer
            ));
        }
        if (max - min) % step != 0 {
            return Err(format!(
                "{}: max - min is not a whole number of steps",
                self.pointer
            ));
        }
        let len = (max - min) / step + 1;
        if len > i64::from(MAX_GRID) {
            return Err(format!("{}: {len} values, more than 4096", self.pointer));
        }
        Ok(Grid {
            kind: self.kind,
            encoding: self.encoding,
            min,
            step,
            len: len as u32,
            places,
        })
    }
}

impl Grid {
    pub fn len(&self) -> u32 {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The scaled-decimal integer at position `i`.
    pub fn scaled(&self, i: u32) -> i64 {
        self.min + i64::from(i) * self.step
    }

    /// The JSON written into the config at position `i`: an integer, a decimal string with the grid's places, or
    /// the nearest raw `Fx` (rule 3).
    pub fn value(&self, i: u32) -> Value {
        let v = self.scaled(i);
        match (self.kind, self.encoding) {
            (ParamKind::Int, _) => Value::from(v),
            (ParamKind::Fx, Some(Encoding::Raw)) => {
                let denom = 10i64.pow(self.places);
                Value::from(round_half_even(i128::from(v) * 65536, i128::from(denom)))
            }
            (ParamKind::Fx, _) => Value::from(print_decimal(v, self.places)),
        }
    }

    /// The position whose value is nearest `base` (the base config's value, written as the grid writes values), ties
    /// to the lower, and whether it equals `base` exactly; `None` if `base` is not a value the grid can place. The
    /// tuner starts a parameter at its base value from this position (rule 22).
    pub fn nearest(&self, base: &Value) -> Option<(u32, bool)> {
        // A value as an integer in units of 10^-9, so integers and decimal text compare alike.
        let key = |v: &Value| -> Option<i128> {
            match v {
                Value::Number(n) => n.as_i64().map(|n| i128::from(n) * 1_000_000_000),
                Value::String(s) => {
                    let (m, places) = decimal(s).ok()?;
                    Some(i128::from(m) * 10i128.pow(9u32.checked_sub(places)?))
                }
                _ => None,
            }
        };
        let at = key(base)?;
        let mut best = (0u32, i128::MAX);
        for p in 0..self.len {
            let distance = key(&self.value(p)).map_or(i128::MAX, |k| (k - at).abs());
            if distance < best.1 {
                best = (p, distance);
            }
        }
        Some((best.0, best.1 == 0))
    }
}

/// `-?[0-9]+(\.[0-9]+)?` read exactly as an integer and its decimal places (at most 9, at most 18 digits).
pub(crate) fn decimal(s: &str) -> Result<(i64, u32), String> {
    let (neg, body) = s.strip_prefix('-').map_or((false, s), |rest| (true, rest));
    let (int, frac) = body.split_once('.').unwrap_or((body, ""));
    let digits_ok = |d: &str| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit());
    if !digits_ok(int) || (body.contains('.') && !digits_ok(frac)) {
        return Err(format!("{s:?} is not a decimal number"));
    }
    if frac.len() > 9 || int.len() + frac.len() > 18 {
        return Err(format!(
            "{s:?} has too many digits (at most 9 decimal places)"
        ));
    }
    let v: i64 = format!("{int}{frac}")
        .parse()
        .map_err(|_| format!("{s:?} is too large"))?;
    Ok((if neg { -v } else { v }, frac.len() as u32))
}

fn print_decimal(v: i64, places: u32) -> String {
    if places == 0 {
        return v.to_string();
    }
    let scale = 10i64.pow(places);
    let sign = if v < 0 { "-" } else { "" };
    let a = v.unsigned_abs();
    let s = scale as u64;
    format!("{sign}{}.{:0width$}", a / s, a % s, width = places as usize)
}

fn round_half_even(num: i128, denom: i128) -> i64 {
    let q = num.div_euclid(denom);
    let r = num.rem_euclid(denom);
    let up = match (2 * r).cmp(&denom) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Equal => q % 2 != 0,
        std::cmp::Ordering::Less => false,
    };
    (q + i128::from(up)) as i64
}
