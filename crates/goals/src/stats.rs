//! Percentiles with censoring and means, in integers (rules 12 and 13).

use fixed::isqrt_u64;
use serde::{Deserialize, Serialize};

/// A statistic's value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Estimate {
    At(i64),
    /// Later than the tick limit: the rank fell among runs that never reached the stop.
    NotReached,
    /// No run had a value.
    NoData,
}

/// One side of a statistic's interval.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Bound {
    /// No bound on that side.
    Open,
    At(i64),
    NotReached,
}

/// A statistic over one goal's runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    pub estimate: Estimate,
    /// Lower and upper, approximately 95 percent.
    pub interval: [Bound; 2],
    /// The values used: reached and censored runs for a time-to metric, else the runs with a value.
    pub runs: u32,
    pub censored: u32,
    pub missing: u32,
}

/// The largest magnitude a value used in a `Mean` may have: `2^40` (rule 13), which keeps sums of squares in `i128`.
pub const MEAN_LIMIT: i64 = 1 << 40;

/// The floor of the square root of `x`.
pub fn isqrt_u128(x: u128) -> u128 {
    if x < 2 {
        return x;
    }
    // Start above the root and step down with Newton's method; every step stays above until it reaches the floor.
    let mut r = 1u128 << (128 - x.leading_zeros()).div_ceil(2);
    loop {
        let next = (r + x / r) / 2;
        if next >= r {
            return r;
        }
        r = next;
    }
}

/// The nearest rank `k = ceil(p n / 100)` and the interval's order-statistic ranks `l` and `u` for the `p`-th
/// percentile of `n` values (rule 13): with `r = ceil(sqrt(n p (100 - p) 10^4))`, `l = floor((n p 10^4 - 196 r) /
/// 10^6)` and `u = ceil((n p 10^4 + 196 r) / 10^6) + 1`, the normal approximation to the binomial ranks.
pub fn ranks(n: u32, p: u32) -> (u32, i64, i64) {
    let (n64, p64) = (u64::from(n), u64::from(p));
    let k = (n64 * p64).div_ceil(100) as u32;
    let x = n64 * p64 * (100 - p64) * 10_000;
    let mut r = u64::from(isqrt_u64(x));
    if r * r != x {
        r += 1;
    }
    let centre = (n64 * p64 * 10_000) as i64;
    let spread = 196 * r as i64;
    let l = (centre - spread).div_euclid(1_000_000);
    let u = -(-(centre + spread)).div_euclid(1_000_000) + 1;
    (k, l, u)
}

/// The `p`-th percentile of `values` with its interval (rule 13). With `censoring` (a `TimeTo` metric) a missing
/// value is a run that never reached its stop, ranked after every run that did; otherwise it is left out and
/// counted as missing. A `p` outside 1..=99 (a resolved file refuses one, a hand-edited report need not) has no data.
pub fn percentile(values: &[Option<i64>], p: u32, censoring: bool) -> Summary {
    let mut reached: Vec<i64> = values.iter().flatten().copied().collect();
    reached.sort_unstable();
    let absent = (values.len() - reached.len()) as u32;
    let (censored, missing) = if censoring { (absent, 0) } else { (0, absent) };
    let m = reached.len() as i64;
    let n = m + i64::from(censored);
    if n == 0 || !(1..=99).contains(&p) {
        return Summary {
            estimate: Estimate::NoData,
            interval: [Bound::Open; 2],
            runs: 0,
            censored,
            missing,
        };
    }
    let (k, l, u) = ranks(n as u32, p);
    let at = |rank: i64| match rank <= m {
        true => Bound::At(reached[(rank - 1) as usize]),
        false => Bound::NotReached,
    };
    let estimate = match at(i64::from(k)) {
        Bound::At(v) => Estimate::At(v),
        _ => Estimate::NotReached,
    };
    let lower = if l < 1 { Bound::Open } else { at(l) };
    let upper = match u > n {
        true if censored > 0 => Bound::NotReached,
        true => Bound::Open,
        false => at(u),
    };
    Summary {
        estimate,
        interval: [lower, upper],
        runs: n as u32,
        censored,
        missing,
    }
}

/// The mean of the present values, floored, with the interval `mean -/+ 1.96 s / sqrt(n)` rounded outward (rule 13;
/// approximate). Both bounds are `Open` below two values. A value outside `-2^40..=2^40` is refused with its index
/// in `values`, so the caller reports the goal as `NoData` naming the run.
pub fn mean(values: &[Option<i64>]) -> Result<Summary, usize> {
    if let Some(i) = values
        .iter()
        .position(|v| v.is_some_and(|v| !(-MEAN_LIMIT..=MEAN_LIMIT).contains(&v)))
    {
        return Err(i);
    }
    let present: Vec<i128> = values.iter().flatten().map(|v| i128::from(*v)).collect();
    let n = present.len() as i128;
    let missing = (values.len() - present.len()) as u32;
    let mut summary = Summary {
        estimate: Estimate::NoData,
        interval: [Bound::Open; 2],
        runs: n as u32,
        censored: 0,
        missing,
    };
    if n == 0 {
        return Ok(summary);
    }
    let sum: i128 = present.iter().sum();
    summary.estimate = Estimate::At(sum.div_euclid(n) as i64);
    if n < 2 {
        return Ok(summary);
    }
    // n h = 1.96 sqrt(D / (n - 1)) with D = n sum(x^2) - sum^2; t = ceil(n h) = ceil(sqrt(ceil(2401 D / (625 (n -
    // 1))))), split so no product leaves i128 (D < 2^121 for n up to 2^20 values of at most 2^40).
    let squares: i128 = present.iter().map(|v| v * v).sum();
    let d = (n * squares - sum * sum) as u128;
    let y = 625 * (n - 1) as u128;
    let x = 2401 * (d / y) + (2401 * (d % y)).div_ceil(y);
    let mut t = isqrt_u128(x);
    if t * t != x {
        t += 1;
    }
    let t = t as i128;
    summary.interval = [
        Bound::At((sum - t).div_euclid(n) as i64),
        Bound::At(-(-(sum + t)).div_euclid(n) as i64),
    ];
    Ok(summary)
}
