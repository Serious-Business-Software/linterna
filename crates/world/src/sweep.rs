use std::cmp::Ordering;

use fixed::{Fx, Vec2Fx, WorldPos};

use crate::coords::UNIT;
use crate::geometry::{Fraction, check_grid};
use crate::{QueryError, TileCoord, TileMap, WorldAabb, overlaps_solid};

pub const MAX_SWEEP_DELTA: Fx = Fx::from_int(64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SweepResult {
    pub bounds: WorldAabb,
    pub blocked: [bool; 2],
}

/// Sweeps a box to its first solid contact, then slides along any unblocked axis.
pub fn sweep_aabb(
    map: &TileMap,
    mut bounds: WorldAabb,
    delta: Vec2Fx,
) -> Result<SweepResult, QueryError> {
    let mut remaining = [delta.x, delta.y].map(|v| i64::from(v.raw()));
    if remaining
        .iter()
        .any(|v| v.abs() > i64::from(MAX_SWEEP_DELTA.raw()))
    {
        return Err(QueryError::SweepLimit);
    }
    let end = translate(bounds, remaining);
    check_grid(end.min)?;
    check_grid(end.max)?;
    if overlaps_solid(map, bounds)? {
        return Err(QueryError::InitialOverlap);
    }

    let mut blocked = [false; 2];
    while remaining != [0; 2] {
        let Some(hit) = first_impact(map, bounds, remaining) else {
            bounds = translate(bounds, remaining);
            break;
        };
        // Integer division rounds the advance toward the start.
        let advance = remaining.map(|v| v * hit.time.numerator / hit.time.denominator);
        bounds = translate(bounds, advance);
        for axis in 0..2 {
            if hit.blocked[axis] {
                blocked[axis] = true;
                remaining[axis] = 0;
            } else {
                remaining[axis] -= advance[axis];
            }
        }
    }

    Ok(SweepResult { bounds, blocked })
}

/// Where a box ended up after `move_box`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoxMove {
    /// The box's new centre.
    pub center: WorldPos,
    /// Which axes were stopped by a solid tile, `[x, y]`.
    pub blocked: [bool; 2],
}

impl BoxMove {
    /// Whether the box was stopped on either axis.
    pub fn hit(&self) -> bool {
        self.blocked[0] || self.blocked[1]
    }
}

/// Moves a box given by its centre and half size by `delta`, stopping at solid tiles and
/// sliding along them like `sweep_aabb`, and returns the new centre.
pub fn move_box(
    map: &TileMap,
    center: WorldPos,
    half: Vec2Fx,
    delta: Vec2Fx,
) -> Result<BoxMove, QueryError> {
    let bounds = WorldAabb::new(center - half, center + half)?;
    let swept = sweep_aabb(map, bounds, delta)?;
    Ok(BoxMove {
        center: swept.bounds.min() + half,
        blocked: swept.blocked,
    })
}

fn translate(bounds: WorldAabb, delta: [i64; 2]) -> WorldAabb {
    WorldAabb {
        min: std::array::from_fn(|axis| bounds.min[axis] + delta[axis]),
        max: std::array::from_fn(|axis| bounds.max[axis] + delta[axis]),
    }
}

struct Impact {
    time: Fraction,
    blocked: [bool; 2],
    has_face: bool,
}

fn first_impact(map: &TileMap, bounds: WorldAabb, delta: [i64; 2]) -> Option<Impact> {
    let end = translate(bounds, delta);
    // Include cells that only touch the swept rectangle, on either side.
    let lo: [i32; 2] = std::array::from_fn(|axis| {
        let raw = bounds.min[axis].min(end.min[axis]);
        (raw - 1).div_euclid(UNIT).max(i64::from(i32::MIN)) as i32
    });
    let hi: [i32; 2] = std::array::from_fn(|axis| {
        let raw = bounds.max[axis].max(end.max[axis]);
        raw.div_euclid(UNIT).min(i64::from(i32::MAX)) as i32
    });

    let mut first: Option<Impact> = None;
    for y in lo[1]..=hi[1] {
        for x in lo[0]..=hi[0] {
            if !map.get(TileCoord { x, y }).solid {
                continue;
            }
            let Some(hit) = tile_impact(bounds, delta, [x, y].map(|v| i64::from(v) * UNIT)) else {
                continue;
            };
            match &mut first {
                None => first = Some(hit),
                // Prefer face contacts at the same time so corners along a wall
                // do not block a slide. Keep all tied face axes.
                Some(earliest) => match hit
                    .time
                    .cmp(earliest.time)
                    .then_with(|| earliest.has_face.cmp(&hit.has_face))
                {
                    Ordering::Less => *earliest = hit,
                    Ordering::Equal => {
                        for (blocked, new) in earliest.blocked.iter_mut().zip(hit.blocked) {
                            *blocked |= new;
                        }
                    }
                    Ordering::Greater => {}
                },
            }
        }
    }
    first
}

fn tile_impact(bounds: WorldAabb, delta: [i64; 2], tile_min: [i64; 2]) -> Option<Impact> {
    let mut entry = Fraction::ZERO;
    let mut exit: Option<Fraction> = None;
    let mut blocked = [false; 2];
    for (axis, speed) in delta.into_iter().enumerate() {
        let near = tile_min[axis];
        let far = near + UNIT;
        let min = bounds.min[axis];
        let max = bounds.max[axis];
        if speed == 0 {
            if max <= near || far <= min {
                return None;
            }
            continue;
        }
        let (enter_at, leave_at) = if speed > 0 {
            (near - max, far - min)
        } else {
            (min - far, max - near)
        };
        let enter = Fraction {
            numerator: enter_at,
            denominator: speed.abs(),
        };
        let leave = Fraction {
            numerator: leave_at,
            denominator: speed.abs(),
        };
        match enter.cmp(entry) {
            Ordering::Less => {}
            Ordering::Equal => blocked[axis] = true,
            Ordering::Greater => {
                entry = enter;
                blocked = [false; 2];
                blocked[axis] = true;
            }
        }
        if exit.is_none_or(|prior| leave.cmp(prior).is_lt()) {
            exit = Some(leave);
        }
    }
    // No entering axis means the box is already inside the slabs or moving away.
    if blocked == [false; 2]
        || entry.numerator > entry.denominator
        || exit.is_some_and(|leave| !entry.cmp(leave).is_lt())
    {
        return None;
    }
    Some(Impact {
        time: entry,
        blocked,
        has_face: blocked[0] != blocked[1],
    })
}
