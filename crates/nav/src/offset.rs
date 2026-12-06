//! Shrinking walkable polygons by an agent radius.

use fixed::{Fx, isqrt_u64};

use crate::geom::{NavError, Point, polygon_area2, segments_touch};

/// Offsets the outer boundary inward and holes outward by `radius`.
///
/// The returned outer loop winds counterclockwise and every hole winds clockwise. A radius of
/// zero returns the input loops unchanged. Consecutive offset edges are joined at their line
/// intersection; if any loop collapses or crosses itself the radius is too large.
pub fn shrink_polygons(
    outer: &[Point],
    holes: &[Vec<Point>],
    radius: Fx,
) -> Result<(Vec<Point>, Vec<Vec<Point>>), NavError> {
    if radius.raw() < 0 {
        return Err(NavError::RadiusTooLarge);
    }
    let outer = offset_ring(outer, radius, true)?;
    let mut shrunk = Vec::with_capacity(holes.len());
    for hole in holes {
        shrunk.push(offset_ring(hole, radius, false)?);
    }
    Ok((outer, shrunk))
}

fn offset_ring(
    points: &[Point],
    radius: Fx,
    counterclockwise: bool,
) -> Result<Vec<Point>, NavError> {
    if points.len() < 3 {
        return Err(NavError::TooFewVertices);
    }
    let area = polygon_area2(points);
    if area == 0 {
        return Err(NavError::Degenerate);
    }
    let mut ring = points.to_vec();
    if (area > 0) != counterclockwise {
        ring.reverse();
    }
    if radius.raw() == 0 {
        return Ok(ring);
    }
    let mut shifted = Vec::with_capacity(ring.len());
    for i in 0..ring.len() {
        let a = ring[i];
        let b = ring[(i + 1) % ring.len()];
        let dx = i64::from(b.x.raw()) - i64::from(a.x.raw());
        let dy = i64::from(b.y.raw()) - i64::from(a.y.raw());
        let length = i64::from(isqrt_u64((dx * dx + dy * dy) as u64));
        if length == 0 {
            return Err(NavError::Degenerate);
        }
        let shift_x = (-dy * i64::from(radius.raw())) / length;
        let shift_y = (dx * i64::from(radius.raw())) / length;
        let shifted_point = |p: Point| -> Result<Point, NavError> {
            let x = i64::from(p.x.raw()) + shift_x;
            let y = i64::from(p.y.raw()) + shift_y;
            Ok(Point::new(to_fx(x)?, to_fx(y)?))
        };
        shifted.push((shifted_point(a)?, dx, dy));
    }
    let mut result = Vec::with_capacity(ring.len());
    for i in 0..shifted.len() {
        let (p, dx1, dy1) = shifted[i];
        let (q, dx2, dy2) = shifted[(i + 1) % shifted.len()];
        let denominator = i128::from(dx1) * i128::from(dy2) - i128::from(dy1) * i128::from(dx2);
        if denominator == 0 {
            result.push(q);
            continue;
        }
        let rx = i128::from(q.x.raw()) - i128::from(p.x.raw());
        let ry = i128::from(q.y.raw()) - i128::from(p.y.raw());
        let numerator = rx * i128::from(dy2) - ry * i128::from(dx2);
        let x = i128::from(p.x.raw()) + numerator * i128::from(dx1) / denominator;
        let y = i128::from(p.y.raw()) + numerator * i128::from(dy1) / denominator;
        result.push(Point::new(
            to_fx(i64::try_from(x).map_err(|_| NavError::OutOfRange)?)?,
            to_fx(i64::try_from(y).map_err(|_| NavError::OutOfRange)?)?,
        ));
    }
    if polygon_area2(&result) == 0 || crossed(&result) {
        return Err(NavError::RadiusTooLarge);
    }
    if (polygon_area2(&result) > 0) != counterclockwise {
        return Err(NavError::RadiusTooLarge);
    }
    for i in 0..result.len() {
        let a = result[i];
        let b = result[(i + 1) % result.len()];
        let (_, dx, dy) = shifted[(i + 1) % shifted.len()];
        let dot = (i64::from(b.x.raw()) - i64::from(a.x.raw())) * dx
            + (i64::from(b.y.raw()) - i64::from(a.y.raw())) * dy;
        if dot <= 0 {
            return Err(NavError::RadiusTooLarge);
        }
    }
    Ok(result)
}

fn to_fx(value: i64) -> Result<Fx, NavError> {
    let value = i32::try_from(value).map_err(|_| NavError::OutOfRange)?;
    Ok(Fx(value))
}

fn crossed(points: &[Point]) -> bool {
    for i in 0..points.len() {
        let a = points[i];
        let b = points[(i + 1) % points.len()];
        for j in (i + 2)..points.len() {
            if i == 0 && j == points.len() - 1 {
                continue;
            }
            if segments_touch(a, b, points[j], points[(j + 1) % points.len()]) {
                return true;
            }
        }
    }
    false
}
