//! Clipping a polyline by a convex cutter (shapes and maps contract, fixed rule 8).

use std::cmp::Ordering;

use fixed::{Fx, Vec2Fx};

use crate::ring::orient;
use crate::subtract::check_cutter;
use crate::wide::cmp_products;
use crate::{GeomError, round_div};

/// `p / q` against `r / s`, both denominators positive.
fn compare(p: (i128, i128), r: (i128, i128)) -> Ordering {
    cmp_products(p.0, r.1, r.0, p.1)
}

/// The point at `t = n / d` along `a -> b`, each axis rounded once by rule 1.
fn at(a: Vec2Fx, b: Vec2Fx, (n, d): (i128, i128)) -> Result<Vec2Fx, GeomError> {
    let axis = |a: Fx, b: Fx| -> Result<Fx, GeomError> {
        let (a, b) = (i128::from(a.raw()), i128::from(b.raw()));
        let value = round_div(a * d + (b - a) * n, d)?;
        Ok(Fx(i32::try_from(value).map_err(|_| GeomError::OutOfRange)?))
    };
    Ok(Vec2Fx::new(axis(a.x, b.x)?, axis(a.y, b.y)?))
}

/// The open interval of `t` in `0..=1` where `a -> b` is strictly inside the cutter, if any.
fn inside(cutter: &[Vec2Fx], a: Vec2Fx, b: Vec2Fx) -> Option<((i128, i128), (i128, i128))> {
    let (mut low, mut high) = ((0, 1), (1, 1));
    let n = cutter.len();
    for j in 0..n {
        let (c, d) = (cutter[j], cutter[(j + 1) % n]);
        let (sa, sb) = (orient(c, d, a), orient(c, d, b));
        if sa <= 0 && sb <= 0 {
            return None;
        }
        if sb > sa && compare((-sa, sb - sa), low) == Ordering::Greater {
            low = (-sa, sb - sa);
        } else if sb < sa && compare((sa, sa - sb), high) == Ordering::Less {
            high = (sa, sa - sb);
        }
    }
    (compare(low, high) == Ordering::Less).then_some((low, high))
}

/// The parts of the open polyline `points` outside the convex, counterclockwise `cutter`: only
/// what lies in the cutter's open interior is removed, so parts along or touching its boundary
/// stay. New ends round once by rule 1; repeated points from rounding are dropped, and so are
/// parts that shrink to a single point. A closed polyline is passed with its first point
/// repeated at the end.
pub fn clip_polyline(points: &[Vec2Fx], cutter: &[Vec2Fx]) -> Result<Vec<Vec<Vec2Fx>>, GeomError> {
    if points.len() < 2 {
        return Err(GeomError::TooFewPoints);
    }
    check_cutter(cutter)?;
    let mut parts = Vec::new();
    let mut current = vec![points[0]];
    let mut finish = |part: Vec<Vec2Fx>| {
        let mut part = part;
        part.dedup();
        if part.len() >= 2 {
            parts.push(part);
        }
    };
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        match inside(cutter, a, b) {
            None => current.push(b),
            Some((low, high)) => {
                current.push(at(a, b, low)?);
                finish(std::mem::take(&mut current));
                current = vec![at(a, b, high)?, b];
            }
        }
    }
    finish(current);
    Ok(parts)
}
