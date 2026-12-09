use fixed::{Fx, Vec2Fx, WorldPos, isqrt_u64};

use crate::coords::{UNIT, raw_pos};
use crate::geometry::{Fraction, check_grid};
use crate::{QueryError, Tile, TileCoord, TileMap};

pub const MAX_RAY_DELTA: Fx = Fx::from_int(1024);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RayHit {
    pub tile: TileCoord,
    pub distance: Fx,
}

/// Returns the first solid tile touched by the closed segment.
pub fn raycast(
    map: &TileMap,
    start: WorldPos,
    end: WorldPos,
) -> Result<Option<RayHit>, QueryError> {
    let (origin, delta) = segment(start, end)?;
    Ok(
        first_match(map, origin, delta, |tile| tile.solid).map(|(tile, time)| {
            let [dx, dy] = delta.map(i128::from);
            let n = i128::from(time.numerator);
            let d = i128::from(time.denominator);
            let square = (dx * dx + dy * dy) * n * n / (d * d);
            RayHit {
                tile,
                distance: Fx(isqrt_u64(square as u64) as i32),
            }
        }),
    )
}

/// Whether the closed segment from `start` to `end` touches no opaque tile.
///
/// `Ok(true)` means the view is clear and `Ok(false)` means an opaque tile is in the way.
/// The tiles holding both ends count, so a viewer inside an opaque tile sees nothing. An
/// error means the question could not be asked: either end lies outside the tile grid
/// (`OutOfRange`), or the segment spans more than `MAX_RAY_DELTA` on an axis (`RayLimit`).
/// Callers that only care about seeing usually treat an error as not seen.
pub fn line_of_sight(map: &TileMap, start: WorldPos, end: WorldPos) -> Result<bool, QueryError> {
    let (origin, delta) = segment(start, end)?;
    Ok(first_match(map, origin, delta, |tile| tile.opaque).is_none())
}

/// The shape of what a viewer notices, for `in_view_cone`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewCone {
    /// How far the viewer sees, inclusive.
    pub range: Fx,
    /// The cosine of half the cone's angle. Zero sees the half plane in front, `Fx::ONE`
    /// only straight ahead and `-Fx::ONE` all around.
    pub min_cos: Fx,
    /// Anything this close (inclusive) is noticed whatever the facing.
    pub near: Fx,
}

/// Whether a viewer at `eye` facing `facing` (any length) notices `target`: within the
/// cone's range, inside its angle or within `near`, and with a clear `line_of_sight`. A
/// line-of-sight error counts as not seen. Integer maths only; the angle test compares
/// `dot(gap, facing)` with `min_cos * |gap| * |facing|`.
pub fn in_view_cone(
    map: &TileMap,
    eye: WorldPos,
    facing: Vec2Fx,
    target: WorldPos,
    cone: ViewCone,
) -> bool {
    let gap = target - eye;
    let distance = gap.length_raw();
    let limit = |v: Fx| v.raw().max(0) as u32;
    if distance > limit(cone.range) {
        return false;
    }
    if distance > limit(cone.near) {
        let raw = |v: Fx| i128::from(v.raw());
        let dot = raw(gap.x) * raw(facing.x) + raw(gap.y) * raw(facing.y);
        let need = raw(cone.min_cos) * i128::from(distance) * i128::from(facing.length_raw());
        if dot * i128::from(UNIT) < need {
            return false;
        }
    }
    line_of_sight(map, eye, target).unwrap_or(false)
}

fn segment(start: WorldPos, end: WorldPos) -> Result<([i64; 2], [i64; 2]), QueryError> {
    let start = raw_pos(start);
    let end = raw_pos(end);
    check_grid(start)?;
    check_grid(end)?;
    let delta: [i64; 2] = std::array::from_fn(|axis| end[axis] - start[axis]);
    if delta
        .iter()
        .any(|v| v.abs() > i64::from(MAX_RAY_DELTA.raw()))
    {
        return Err(QueryError::RayLimit);
    }
    Ok((start, delta))
}

struct Axis {
    cell: i64,
    step: i64,
    speed: i64,
    distance: i64,
    along_line: bool,
}

impl Axis {
    fn new(raw: i64, delta: i64) -> Self {
        let [lo, hi] = point_cells(raw);
        // Start in the cell occupied just after time zero.
        let (cell, distance) = match delta.cmp(&0) {
            std::cmp::Ordering::Less => (lo, raw - lo * UNIT),
            std::cmp::Ordering::Equal => (hi, 0),
            std::cmp::Ordering::Greater => (hi, (hi + 1) * UNIT - raw),
        };
        Self {
            cell,
            step: delta.signum(),
            speed: delta.abs(),
            distance,
            along_line: delta == 0 && lo != hi,
        }
    }

    fn next(&self) -> Option<Fraction> {
        (self.step != 0).then_some(Fraction {
            numerator: self.distance,
            denominator: self.speed,
        })
    }

    fn visit(&mut self, crosses: bool) -> [i64; 2] {
        if crosses {
            let before = self.cell;
            self.cell += self.step;
            self.distance += UNIT;
            [before.min(self.cell), before.max(self.cell)]
        } else {
            [self.cell - i64::from(self.along_line), self.cell]
        }
    }
}

fn point_cells(raw: i64) -> [i64; 2] {
    let cell = raw.div_euclid(UNIT);
    [cell - i64::from(raw.rem_euclid(UNIT) == 0), cell]
}

fn first_match(
    map: &TileMap,
    origin: [i64; 2],
    delta: [i64; 2],
    matches: impl Fn(Tile) -> bool,
) -> Option<(TileCoord, Fraction)> {
    if let Some(tile) = matching_cell(map, origin.map(point_cells), &matches) {
        return Some((tile, Fraction::ZERO));
    }

    let mut axes: [Axis; 2] = std::array::from_fn(|axis| Axis::new(origin[axis], delta[axis]));
    loop {
        let next = [axes[0].next(), axes[1].next()];
        let time = next.into_iter().flatten().min_by(|a, b| a.cmp(*b))?;
        if time.numerator > time.denominator {
            return None;
        }
        // A tied crossing uses both neighboring cells on each crossed axis.
        let cells = std::array::from_fn(|axis| {
            let crosses = next[axis].is_some_and(|at| at.cmp(time).is_eq());
            axes[axis].visit(crosses)
        });
        if let Some(tile) = matching_cell(map, cells, &matches) {
            return Some((tile, time));
        }
    }
}

fn matching_cell(
    map: &TileMap,
    [[left, right], [bottom, top]]: [[i64; 2]; 2],
    matches: impl Fn(Tile) -> bool,
) -> Option<TileCoord> {
    for x in left..=right {
        for y in bottom..=top {
            if let (Ok(x), Ok(y)) = (i32::try_from(x), i32::try_from(y)) {
                let tile = TileCoord { x, y };
                if matches(map.get(tile)) {
                    return Some(tile);
                }
            }
        }
    }
    None
}
