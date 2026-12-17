//! Rule 8: curves between keys. Bezier curves are baked once at load into 15 points by exact integer de Casteljau
//! and then evaluated as a polyline; everything is integer and rounds the same way on every machine.

use crate::anim::{Curve, DeformKey, Key, Timeline};
use crate::data::SkeletonData;

/// Rounds `n / d` (with `d > 0`) to the nearest integer, ties to even.
pub fn round_div(n: i128, d: i128) -> i128 {
    let (q, r) = (n.div_euclid(d), n.rem_euclid(d));
    match (2 * r).cmp(&d) {
        core::cmp::Ordering::Greater => q + 1,
        core::cmp::Ordering::Equal if q % 2 != 0 => q + 1,
        _ => q,
    }
}

/// The 15 points of the cubic from `(t0, v0)` through `control` to `(t1, v1)` at parameters 1/16 to 15/16: exact
/// de Casteljau (`(16-k)^3 P0 + 3 (16-k)^2 k P1 + 3 (16-k) k^2 P2 + k^3 P3`, over 4096) rounded to nearest, ties to
/// even, then clamped to `[t0, t1]` in time and made non-decreasing in time by a running maximum.
pub fn bake(start: (u32, i64), control: [(u32, i64); 2], end: (u32, i64)) -> [(u32, i64); 15] {
    let points = [start, control[0], control[1], end];
    let mut out = [(0u32, 0i64); 15];
    let mut latest = start.0;
    for (k, slot) in (1i128..16).zip(out.iter_mut()) {
        let w = [
            (16 - k).pow(3),
            3 * (16 - k).pow(2) * k,
            3 * (16 - k) * k * k,
            k.pow(3),
        ];
        let t: i128 = w.iter().zip(points).map(|(w, p)| w * i128::from(p.0)).sum();
        let v: i128 = w.iter().zip(points).map(|(w, p)| w * i128::from(p.1)).sum();
        let (lo, hi) = (start.0.min(end.0), start.0.max(end.0));
        let t = round_div(t, 4096).clamp(i128::from(lo), i128::from(hi)) as u32;
        latest = latest.max(t);
        let v = round_div(v, 4096).clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64;
        *slot = (latest, v);
    }
    out
}

/// How an interpolation rounds: bone channels and IK mixes floor, colours round to nearest, ties to even (rule 10).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Round {
    Floor,
    Nearest,
}

/// `v0 + (v1 - v0) * (t - t0) / (t1 - t0)`, flooring, for `t0 <= t <= t1`; a zero-length span gives `v1`.
pub fn lerp(t: u32, start: (u32, i64), end: (u32, i64)) -> i64 {
    lerp_with(t, start, end, Round::Floor)
}

fn lerp_with(t: u32, (t0, v0): (u32, i64), (t1, v1): (u32, i64), round: Round) -> i64 {
    if t1 <= t0 {
        return v1;
    }
    let span = i128::from(t1 - t0);
    let num = (i128::from(v1) - i128::from(v0)) * i128::from(t.saturating_sub(t0));
    // Rounding the whole value, not the step, so a tie goes to the even value.
    let whole = i128::from(v0) * span + num;
    let v = match round {
        Round::Floor => whole.div_euclid(span),
        Round::Nearest => round_div(whole, span),
    };
    v.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
}

/// The value at `t` of the segment from `(t0, v0)` to `(t1, v1)` under `curve`, for `t0 <= t < t1`, flooring.
pub fn segment(curve: &Curve, t: u32, start: (u32, i64), end: (u32, i64)) -> i64 {
    segment_with(curve, t, start, end, Round::Floor)
}

fn segment_with(curve: &Curve, t: u32, start: (u32, i64), end: (u32, i64), round: Round) -> i64 {
    let lerp = |t, a, b| lerp_with(t, a, b, round);
    match curve {
        Curve::Linear => lerp(t, start, end),
        Curve::Stepped => start.1,
        Curve::Bezier(b) => {
            let mut line = [start; 17];
            line[1..16].copy_from_slice(&b.baked);
            line[16] = end;
            // The last point whose time is at most `t`; a zero-length segment then takes its later point.
            let j = line.partition_point(|p| p.0 <= t).saturating_sub(1).min(15);
            lerp(t, line[j], line[j + 1])
        }
    }
}

/// A channel's value at `t`: its first key's value before it, its last key's after it, otherwise the curve of the
/// key before `t`, flooring. `None` for a channel with no keys.
pub fn sample(keys: &[Key], t: u32) -> Option<i64> {
    sample_with(keys, t, Round::Floor)
}

/// [`sample`] with the given rounding.
pub fn sample_with(keys: &[Key], t: u32, round: Round) -> Option<i64> {
    let first = keys.first()?;
    let i = keys.partition_point(|k| k.time_us <= t);
    if i == 0 {
        return Some(first.value);
    }
    let (a, next) = (&keys[i - 1], keys.get(i));
    Some(match next {
        None => a.value,
        Some(b) => segment_with(
            &a.curve,
            t,
            (a.time_us, a.value),
            (b.time_us, b.value),
            round,
        ),
    })
}

fn bake_keys(keys: &mut [Key]) {
    for i in 1..keys.len() {
        let end = (keys[i].time_us, keys[i].value);
        let start = (keys[i - 1].time_us, keys[i - 1].value);
        if let Curve::Bezier(b) = &mut keys[i - 1].curve {
            b.baked = bake(start, b.control, end);
        }
    }
}

fn bake_deform(keys: &mut [DeformKey]) {
    for i in 1..keys.len() {
        let (t0, t1) = (keys[i - 1].time_us, keys[i].time_us);
        if let Curve::Bezier(b) = &mut keys[i - 1].curve {
            b.baked = bake((t0, 0), b.control, (t1, 65536));
        }
    }
}

impl SkeletonData {
    /// Bakes every Bezier curve from its control points and the next key (rule 8). `from_json` calls it.
    pub fn bake_curves(&mut self) {
        for timeline in self
            .animations
            .iter_mut()
            .flat_map(|a| a.timelines.iter_mut())
        {
            match timeline {
                Timeline::Bone { keys, .. }
                | Timeline::Color { keys, .. }
                | Timeline::IkMix { keys, .. } => bake_keys(keys),
                Timeline::Deform { keys, .. } => bake_deform(keys),
                _ => {}
            }
        }
    }
}
