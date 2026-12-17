//! Rates per thousand runs with Wilson score intervals, in integers (rule 14).

/// `z^2` for `z = 1.96`, scaled by 10^4.
const Z2: i128 = 38_416;

/// Matching runs per 1000 of `n`, rounded half up; 0 when `n` is 0.
pub fn rate(x: u32, n: u32) -> i64 {
    match n {
        0 => 0,
        n => ((2000 * u64::from(x) + u64::from(n)) / (2 * u64::from(n))) as i64,
    }
}

/// The Wilson score interval at `z = 1.96` for `x` successes in `n` runs, per 1000, rounded outward (the lower bound
/// down, the upper bound up). With `w = Z^2 + 4 Z x (n - x) 10^4 / n` (`Z = z^2 10^4`), the bounds are `(2 x 10^4 +
/// Z -/+ sqrt(w)) / (2 (n 10^4 + Z))`; each per-mille bound is found by comparing squares exactly in `i128`, so it is
/// the exact floor or ceiling. `n` up to 10^6 keeps every product below 2^127.
pub fn wilson(x: u32, n: u32) -> [i64; 2] {
    if n == 0 {
        return [0, 1000];
    }
    let (x, n) = (i128::from(x), i128::from(n));
    let centre = 1000 * (20_000 * x + Z2);
    let step = 2 * (10_000 * n + Z2);
    let wn = Z2 * Z2 * n + 40_000 * Z2 * x * (n - x);
    // Whether `d >= 1000 sqrt(w)`, both sides scaled by `n` to stay in integers.
    let covers = |d: i128| d >= 0 && d * d * n >= 1_000_000 * wn;
    // The lower bound is the largest `a` with `1000 L >= a`; the upper the smallest `b` with `b >= 1000 U`.
    let (mut lo, mut hi) = (0i128, 1000i128);
    while lo < hi {
        let a = (lo + hi + 1) / 2;
        match covers(centre - a * step) {
            true => lo = a,
            false => hi = a - 1,
        }
    }
    let lower = lo;
    let (mut lo, mut hi) = (0i128, 1000i128);
    while lo < hi {
        let b = (lo + hi) / 2;
        match covers(b * step - centre) {
            true => hi = b,
            false => lo = b + 1,
        }
    }
    [lower as i64, lo as i64]
}
