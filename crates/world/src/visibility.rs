use crate::geometry::Fraction;
use crate::{Tile, TileCoord, TileMap};

/// The tiles revealed by a visibility query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VisibilitySet {
    tiles: Vec<TileCoord>,
}

impl VisibilitySet {
    pub fn contains(&self, at: TileCoord) -> bool {
        self.tiles.binary_search(&at).is_ok()
    }

    /// Visits the visible coordinates once each, in ascending `x`, then `y`.
    pub fn iter(&self) -> impl Iterator<Item = TileCoord> + '_ {
        self.tiles.iter().copied()
    }
}

/// Casts symmetric shadows from the center of `eye` using the supplied opacity rule.
/// The eye is always visible. Opaque tiles can be visible and cast shadows beyond
/// themselves. Open tiles see each other reciprocally at the same radius.
/// The radius is an inclusive Euclidean distance between tile centers.
pub fn visible_tiles(
    map: &TileMap,
    eye: TileCoord,
    radius: u32,
    opaque: &impl Fn(Tile) -> bool,
) -> VisibilitySet {
    let mut tiles = vec![eye];
    // One bit per cell, grouped by column for TileCoord order. Defer
    // allocation until enough tiles are visible to justify the scan.
    // Large radii keep the sparse path even if the view is unobstructed.
    let side = if radius <= 256 {
        radius as usize * 2 + 1
    } else {
        0
    };
    let stride = side.div_ceil(64);
    let mut bits = Vec::<u64>::new();
    let left = i64::from(eye.x) - i64::from(radius);
    let top = i64::from(eye.y) - i64::from(radius);
    let mark = |bits: &mut [u64], at: TileCoord| {
        let x = (i64::from(at.x) - left) as usize;
        let y = (i64::from(at.y) - top) as usize;
        bits[x * stride + y / 64] |= 1u64 << (y % 64);
    };
    let mut pending = Vec::new();
    let radius_squared = u64::from(radius).pow(2);

    // Scan the eight octants in adjacent pairs to keep the slopes continuous
    // across each cardinal axis. Diagonal tiles may be reached by both pairs.
    for [dx, dy] in [[1, 0], [0, 1], [-1, 0], [0, -1]] {
        pending.push(Row::FIRST);
        while let Some(mut row) = pending.pop() {
            if row.depth > i64::from(radius) {
                continue;
            }
            let lateral_squared = radius_squared - (row.depth as u64).pow(2);
            let mut previous_wall = None;
            for column in row.columns() {
                let x = i64::from(eye.x) + dx * row.depth - dy * column;
                let y = i64::from(eye.y) + dy * row.depth + dx * column;
                let at = tile_coord(x, y);
                let wall = at.is_none_or(|at| opaque(map.get(at)));

                if let Some(at) = at
                    && column.unsigned_abs().pow(2) <= lateral_squared
                    && (wall || row.contains_center(column))
                {
                    if side == 0 || tiles.len() < 64 {
                        tiles.push(at);
                    } else {
                        if bits.is_empty() {
                            bits.resize(side * stride, 0);
                            for &seen in &tiles {
                                mark(&mut bits, seen);
                            }
                        }
                        mark(&mut bits, at);
                    }
                }

                match (previous_wall, wall) {
                    (Some(true), false) => row.start = row.leading_edge(column),
                    (Some(false), true) => pending.push(Row {
                        end: row.leading_edge(column),
                        ..row.next()
                    }),
                    _ => {}
                }
                previous_wall = Some(wall);
            }
            if previous_wall == Some(false) {
                pending.push(row.next());
            }
        }
    }
    if bits.is_empty() {
        tiles.sort_unstable();
        tiles.dedup();
    } else {
        tiles.clear();
        for (x, column) in bits.chunks_exact(stride).enumerate() {
            for (word, &mask) in column.iter().enumerate() {
                let mut remaining = mask;
                while remaining != 0 {
                    let y = word * 64 + remaining.trailing_zeros() as usize;
                    remaining &= remaining - 1;
                    // Only coordinates accepted by tile_coord were marked.
                    tiles.push(TileCoord {
                        x: (left + x as i64) as i32,
                        y: (top + y as i64) as i32,
                    });
                }
            }
        }
    }
    VisibilitySet { tiles }
}

fn tile_coord(x: i64, y: i64) -> Option<TileCoord> {
    Some(TileCoord {
        x: x.try_into().ok()?,
        y: y.try_into().ok()?,
    })
}

#[derive(Clone, Copy)]
struct Row {
    depth: i64,
    start: Fraction,
    end: Fraction,
}

impl Row {
    const FIRST: Self = Self {
        depth: 1,
        start: Fraction {
            numerator: -1,
            denominator: 1,
        },
        end: Fraction {
            numerator: 1,
            denominator: 1,
        },
    };

    fn columns(self) -> std::ops::RangeInclusive<i64> {
        // Round to the nearest column, with ties rounding inward at each edge.
        // Negation mirrors the tie rule for the ending slope.
        let round_up = |slope: Fraction, depth: i64| {
            let scaled = 2 * i128::from(depth) * i128::from(slope.numerator);
            let denominator = i128::from(slope.denominator);
            (scaled + denominator).div_euclid(2 * denominator) as i64
        };
        round_up(self.start, self.depth)..=-round_up(self.end, -self.depth)
    }

    fn contains_center(self, column: i64) -> bool {
        let center = Fraction {
            numerator: column,
            denominator: self.depth,
        };
        !center.cmp(self.start).is_lt() && !center.cmp(self.end).is_gt()
    }

    fn leading_edge(self, column: i64) -> Fraction {
        // Adjacent wall and floor tiles meet at this half-column slope.
        Fraction {
            numerator: 2 * column - 1,
            denominator: 2 * self.depth,
        }
    }

    fn next(self) -> Self {
        Self {
            depth: self.depth + 1,
            ..self
        }
    }
}
