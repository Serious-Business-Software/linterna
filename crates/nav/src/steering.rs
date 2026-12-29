//! Deterministic fixed-point steering helpers.

use fixed::{Fx, Vec2Fx};

use crate::geom::Point;

/// A neighbour used by separation and local avoidance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SteeringAgent {
    /// Current position.
    pub position: Point,
    /// Current velocity.
    pub velocity: Vec2Fx,
    /// Body radius.
    pub radius: Fx,
}

/// A velocity toward `target` with length `max_speed`.
pub fn seek(position: Point, target: Point, max_speed: Fx) -> Vec2Fx {
    clamp_length(
        target.sub(position).normalize_or_zero().scale(max_speed),
        max_speed,
    )
}

/// A velocity away from `threat` with length `max_speed`.
pub fn flee(position: Point, threat: Point, max_speed: Fx) -> Vec2Fx {
    clamp_length(
        position.sub(threat).normalize_or_zero().scale(max_speed),
        max_speed,
    )
}

/// A velocity toward `target` that slows inside `slow_radius` and stops inside `stop_radius`.
pub fn arrive(
    position: Point,
    target: Point,
    max_speed: Fx,
    slow_radius: Fx,
    stop_radius: Fx,
) -> Vec2Fx {
    let to = target.sub(position);
    let distance = to.length_raw();
    if distance == 0 || distance <= non_negative(stop_radius) as u32 {
        return Vec2Fx::ZERO;
    }
    let slow = non_negative(slow_radius) as u32;
    let speed = if slow > 0 && distance < slow {
        ratio(max_speed, distance, slow)
    } else {
        max_speed
    };
    to.normalize_or_zero().scale(speed)
}

/// Follows `path` from `index`, skipping reached waypoints.
///
/// The last waypoint uses [`arrive`] with the given slow and stop radii. Returns the velocity
/// and the updated waypoint index.
pub fn follow_path(
    position: Point,
    path: &[Point],
    index: usize,
    max_speed: Fx,
    reach: Fx,
    slow_radius: Fx,
    stop_radius: Fx,
) -> (Vec2Fx, usize) {
    let mut next = index;
    let reach = non_negative(reach) as u32;
    while next < path.len() && position.sub(path[next]).length_raw() <= reach {
        next += 1;
    }
    if next >= path.len() {
        return (Vec2Fx::ZERO, next);
    }
    let velocity = if next + 1 == path.len() {
        arrive(position, path[next], max_speed, slow_radius, stop_radius)
    } else {
        seek(position, path[next], max_speed)
    };
    (velocity, next)
}

/// Pushes away from neighbours inside `radius`, weighted by how close each one is.
///
/// The neighbours are read in input order. Coincident neighbours use one of four fixed
/// directions chosen by their index, so the result stays deterministic.
pub fn separation(
    position: Point,
    neighbors: &[SteeringAgent],
    radius: Fx,
    max_speed: Fx,
) -> Vec2Fx {
    let radius = non_negative(radius) as u32;
    let mut force = Vec2Fx::ZERO;
    for (index, neighbor) in neighbors.iter().enumerate() {
        let away = position.sub(neighbor.position);
        let Some(distance) = weighted_distance(away, radius) else {
            continue;
        };
        let direction = if distance == 0 {
            fixed_direction(index)
        } else {
            away.normalize_or_zero()
        };
        let weight = Fx((radius.saturating_sub(distance)) as i32);
        force = force.add(direction.scale(weight));
    }
    clamp_length(force, max_speed)
}

/// A simple reciprocal avoidance velocity for neighbours inside `lookahead`.
///
/// A closing neighbour adds a side-step tangent plus a smaller push apart. The tangent side is
/// chosen from the relative motion so two agents meeting head on turn to opposite sides. The
/// neighbours are read in input order.
pub fn avoid(
    position: Point,
    velocity: Vec2Fx,
    neighbors: &[SteeringAgent],
    radius: Fx,
    lookahead: Fx,
    max_speed: Fx,
) -> Vec2Fx {
    let mut force = Vec2Fx::ZERO;
    let half = Fx(Fx::ONE.raw() / 2);
    for neighbor in neighbors {
        let relative = position.sub(neighbor.position);
        let reach = (non_negative(radius)
            .saturating_add(non_negative(neighbor.radius).saturating_add(non_negative(lookahead))))
            as u32;
        let Some(distance) = weighted_distance(relative, reach) else {
            continue;
        };
        let relative_velocity = velocity.sub(neighbor.velocity);
        let closing = dot(relative, relative_velocity) < 0;
        let touching =
            distance < non_negative(radius).saturating_add(non_negative(neighbor.radius)) as u32;
        if !closing && !touching {
            continue;
        }
        let severity =
            Fx((((i64::from(reach) - i64::from(distance)) << 16) / i64::from(reach)) as i32);
        let side = cross(relative, relative_velocity);
        let sense = if side < 0 { -1 } else { 1 };
        let mut tangent = Vec2Fx::new(relative.y.neg(), relative.x)
            .normalize_or_zero()
            .scale(max_speed.mul(severity));
        if sense < 0 {
            tangent = Vec2Fx::new(tangent.x.neg(), tangent.y.neg());
        }
        let push = relative
            .normalize_or_zero()
            .scale(max_speed.mul(severity).mul(half));
        force = force.add(tangent).add(push);
    }
    clamp_length(force, max_speed)
}

// At the limit both weights are zero. Test squared distances before
// computing a square root, retaining the original neighbor indices.
fn weighted_distance(offset: Vec2Fx, limit: u32) -> Option<u32> {
    let squared = offset.length_sq_raw();
    (squared < u64::from(limit).pow(2)).then(|| fixed::isqrt_u64(squared))
}

fn non_negative(value: Fx) -> i32 {
    value.raw().max(0)
}

fn ratio(max_speed: Fx, numerator: u32, denominator: u32) -> Fx {
    Fx(
        (((i64::from(max_speed.raw()) * i64::from(numerator)) / i64::from(denominator)) as i32)
            .max(0),
    )
}

fn clamp_length(vector: Vec2Fx, max_speed: Fx) -> Vec2Fx {
    let max = non_negative(max_speed) as u32;
    if vector.length_raw() > max {
        vector.normalize_or_zero().scale(Fx(max as i32))
    } else {
        vector
    }
}

fn dot(a: Vec2Fx, b: Vec2Fx) -> i128 {
    i128::from(a.x.raw()) * i128::from(b.x.raw()) + i128::from(a.y.raw()) * i128::from(b.y.raw())
}

fn cross(a: Vec2Fx, b: Vec2Fx) -> i128 {
    i128::from(a.x.raw()) * i128::from(b.y.raw()) - i128::from(a.y.raw()) * i128::from(b.x.raw())
}

fn fixed_direction(index: usize) -> Vec2Fx {
    match index % 4 {
        0 => Vec2Fx::new(Fx::ONE, Fx::ZERO),
        1 => Vec2Fx::new(Fx::ZERO, Fx::ONE),
        2 => Vec2Fx::new(Fx::ONE.neg(), Fx::ZERO),
        _ => Vec2Fx::new(Fx::ZERO, Fx::ONE.neg()),
    }
}
