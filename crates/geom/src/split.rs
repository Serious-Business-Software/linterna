//! Splitting a convex polygon along a line (shapes and maps contract, fixed rule 8): the two
//! crossing points round by rule 1, then each piece is repaired back to a strictly convex ring
//! that starts at its canonical first vertex.

use fixed::{Fx, Vec2Fx};

use crate::ring::orient;
use crate::{GeomError, round_div};

fn wide(v: Vec2Fx) -> [i128; 2] {
    [i128::from(v.x.raw()), i128::from(v.y.raw())]
}

/// Which side of the line through `point` along `direction` a vertex lies: twice the signed area,
/// positive on the left.
fn side(point: Vec2Fx, direction: Vec2Fx, v: Vec2Fx) -> i128 {
    let ([px, py], [dx, dy], [vx, vy]) = (wide(point), wide(direction), wide(v));
    dx * (vy - py) - dy * (vx - px)
}

/// Where the segment from `a` (side `sa`) to `b` (side `sb`, the opposite sign) crosses the line,
/// each axis rounded once by rule 1.
fn crossing(a: Vec2Fx, sa: i128, b: Vec2Fx, sb: i128) -> Result<Vec2Fx, GeomError> {
    let (sign, d) = if sa > sb { (1, sa - sb) } else { (-1, sb - sa) };
    let ([ax, ay], [bx, by]) = (wide(a), wide(b));
    let axis = |a: i128, b: i128| -> Result<Fx, GeomError> {
        let n = a
            .checked_mul(-sb)
            .and_then(|l| b.checked_mul(sa).and_then(|r| l.checked_add(r)))
            .ok_or(GeomError::OutOfRange)?;
        let value = round_div(sign * n, d)?;
        Ok(Fx(i32::try_from(value).map_err(|_| GeomError::OutOfRange)?))
    };
    Ok(Vec2Fx::new(axis(ax, bx)?, axis(ay, by)?))
}

/// Brings a counterclockwise ring back to strict convexity (rule 8): rotate to the canonical first
/// vertex (the smallest `(x, y)`), drop the first vertex whose neighbors' cross product is at most
/// zero (repeated, collinear, flat or reflex), and repeat. `None` when fewer than three remain.
pub fn repair_convex(mut ring: Vec<Vec2Fx>) -> Option<Vec<Vec2Fx>> {
    loop {
        let n = ring.len();
        if n < 3 {
            return None;
        }
        let first = (0..n).min_by_key(|&i| (ring[i].x.raw(), ring[i].y.raw()))?;
        ring.rotate_left(first);
        let bad = (0..n).find(|&i| orient(ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]) <= 0);
        match bad {
            Some(i) => {
                ring.remove(i);
            }
            None => return Some(ring),
        }
    }
}

/// Splits a strictly convex, counterclockwise `core` along the line through `point` along
/// `direction` into `[left, right]` of `direction`. Vertices on the line belong to both pieces.
/// A piece is `None` when the line leaves it fewer than three vertices after repair.
pub fn split_convex_polygon(
    core: &[Vec2Fx],
    point: Vec2Fx,
    direction: Vec2Fx,
) -> Result<[Option<Vec<Vec2Fx>>; 2], GeomError> {
    let n = core.len();
    if n < 3 {
        return Err(GeomError::TooFewPoints);
    }
    if direction == Vec2Fx::ZERO {
        return Err(GeomError::Degenerate);
    }
    if (0..n).any(|i| orient(core[(i + n - 1) % n], core[i], core[(i + 1) % n]) <= 0) {
        return Err(GeomError::NotConvex);
    }
    let sides: Vec<i128> = core.iter().map(|&v| side(point, direction, v)).collect();
    let mut pieces: [Vec<Vec2Fx>; 2] = [Vec::new(), Vec::new()];
    for i in 0..n {
        let j = (i + 1) % n;
        let (sa, sb) = (sides[i], sides[j]);
        if sa >= 0 {
            pieces[0].push(core[i]);
        }
        if sa <= 0 {
            pieces[1].push(core[i]);
        }
        if (sa > 0 && sb < 0) || (sa < 0 && sb > 0) {
            let at = crossing(core[i], sa, core[j], sb)?;
            pieces.iter_mut().for_each(|piece| piece.push(at));
        }
    }
    let [left, right] = pieces;
    Ok([repair_convex(left), repair_convex(right)])
}
