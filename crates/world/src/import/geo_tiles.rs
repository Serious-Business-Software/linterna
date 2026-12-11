//! Tile rasterization of imported geography (shapes and maps contract, fixed rule 9): a tile rule
//! sets every tile whose centre is inside an area (boundary included) or within half the line
//! width of a line (closed), exactly, later features overwriting earlier ones.

use std::collections::BTreeMap;

use fixed::Fx;

use super::ImportError;
use crate::{CHUNK_SIZE, Chunk, ChunkCoord, MAX_BASE_CHUNKS, Tile, TileCoord};

type Raw = [i64; 2];

/// Raw units per tile.
const UNIT: i128 = 1 << 16;
/// The most rasterization work one import may do, whether or not it sets new tiles: scanline
/// rows times edges and every filled tile (rewrites included) for areas, and rows times candidate
/// columns for lines, charged before the work.
pub const MAX_TILE_WORK: u64 = 1 << 28;

fn floor_div(n: i128, d: i128) -> i128 {
    n.div_euclid(d)
}

fn ceil_div(n: i128, d: i128) -> i128 {
    -(-n).div_euclid(d)
}

/// The first tile index whose centre is at or after `n / d` (`d > 0`).
fn first_at_or_after(n: i128, d: i128) -> i128 {
    ceil_div(2 * n - UNIT * d, 2 * UNIT * d)
}

/// The last tile index whose centre is at or before `n / d` (`d > 0`).
fn last_at_or_before(n: i128, d: i128) -> i128 {
    floor_div(2 * n - UNIT * d, 2 * UNIT * d)
}

/// A tile index's centre in raw units.
fn centre(i: i128) -> i128 {
    i * UNIT + UNIT / 2
}

/// `a * a <= b * c` for non-negative values, exactly, without overflow.
fn square_at_most(a: u128, b: u128, c: u128) -> bool {
    let wide = |x: u128, y: u128| -> (u128, u128) {
        let (xh, xl, yh, yl) = (x >> 64, x & u64::MAX as u128, y >> 64, y & u64::MAX as u128);
        let (low, mid1, mid2, high) = (xl * yl, xh * yl, xl * yh, xh * yh);
        let (mid, carry) = mid1.overflowing_add(mid2);
        let (lo, c1) = low.overflowing_add(mid << 64);
        (
            high + (mid >> 64) + ((carry as u128) << 64) + c1 as u128,
            lo,
        )
    };
    wide(a, a) <= wide(b, c)
}

/// The chunks set so far and the work done, with their caps.
pub(crate) struct Raster {
    chunks: BTreeMap<ChunkCoord, Chunk>,
    work: u64,
    budget: u64,
}

impl Raster {
    /// An empty raster allowed `budget` work (`MAX_TILE_WORK` for `build`).
    pub(crate) fn new(budget: u64) -> Self {
        Raster {
            chunks: BTreeMap::new(),
            work: 0,
            budget,
        }
    }

    /// Counts `amount` work against the budget.
    fn charge(&mut self, amount: i128) -> Result<(), ImportError> {
        let amount = u64::try_from(amount.max(0)).unwrap_or(u64::MAX);
        self.work = self.work.saturating_add(amount);
        if self.work > self.budget {
            let message = format!("more than {} rasterization work", self.budget);
            return Err(ImportError::new("geo tiles", message));
        }
        Ok(())
    }

    /// Sets tiles `first..=last` of a row, charging every one, rewrites of set tiles included.
    fn span(&mut self, first: i128, last: i128, row: i128, tile: Tile) -> Result<(), ImportError> {
        if first <= last {
            self.charge(last - first + 1)?;
            self.fill(first, last, row, tile)?;
        }
        Ok(())
    }

    /// Sets tiles `first..=last` of a row (already charged), a chunk at a time, refusing a chunk
    /// past `MAX_BASE_CHUNKS`.
    fn fill(&mut self, first: i128, last: i128, row: i128, tile: Tile) -> Result<(), ImportError> {
        let coord = |v: i128| {
            i32::try_from(v).map_err(|_| ImportError::new("geo tiles", "tile out of range"))
        };
        let (y, last) = (coord(row)?, i64::from(coord(last)?));
        let mut x = i64::from(coord(first)?);
        while x <= last {
            let (chunk, [local, local_y]) = TileCoord { x: x as i32, y }.split();
            let end = last.min(x - i64::from(local) + CHUNK_SIZE as i64 - 1);
            if !self.chunks.contains_key(&chunk) && self.chunks.len() >= MAX_BASE_CHUNKS {
                let message = format!("more than {MAX_BASE_CHUNKS} chunks");
                return Err(ImportError::new("geo tiles", message));
            }
            let cells = self
                .chunks
                .entry(chunk)
                .or_insert_with(|| Chunk::filled(Tile::EMPTY));
            let (from, to) = (usize::from(local), usize::from(local) + (end - x) as usize);
            cells.tiles[usize::from(local_y)][from..=to].fill(tile);
            x = end + 1;
        }
        Ok(())
    }

    /// Every tile whose centre lies inside the rings (even-odd, so holes cut out) or on any edge.
    pub(crate) fn area(&mut self, rings: &[Vec<Raw>], tile: Tile) -> Result<(), ImportError> {
        let all = rings.iter().flatten();
        let (lo, hi) = (all.clone().map(|p| p[1]).min(), all.map(|p| p[1]).max());
        let (Some(lo), Some(hi)) = (lo, hi) else {
            return Ok(());
        };
        let edges: Vec<(Raw, Raw)> = rings
            .iter()
            .flat_map(|ring| (0..ring.len()).map(move |i| (ring[i], ring[(i + 1) % ring.len()])))
            .collect();
        let rows = first_at_or_after(lo.into(), 1)..=last_at_or_before(hi.into(), 1);
        self.charge((rows.end() - rows.start() + 1) * edges.len() as i128)?;
        for row in rows {
            let y = centre(row);
            // Crossings as fractions n / d with d > 0, by the half-open rule.
            let mut crossings: Vec<(i128, i128)> = Vec::new();
            for &(a, b) in &edges {
                let (ax, ay, bx, by) = (a[0] as i128, a[1] as i128, b[0] as i128, b[1] as i128);
                if ay == by {
                    if ay == y {
                        let first = first_at_or_after(ax.min(bx), 1);
                        self.span(first, last_at_or_before(ax.max(bx), 1), row, tile)?;
                    }
                    continue;
                }
                if y < ay.min(by) || y > ay.max(by) {
                    continue;
                }
                let (n, d) = (ax * (by - ay) + (y - ay) * (bx - ax), by - ay);
                let (n, d) = if d < 0 { (-n, -d) } else { (n, d) };
                // A centre exactly on the edge is on the boundary.
                if (2 * n - UNIT * d).rem_euclid(2 * UNIT * d) == 0 {
                    let at = first_at_or_after(n, d);
                    self.span(at, at, row, tile)?;
                }
                if (ay <= y) != (by <= y) {
                    crossings.push((n, d));
                }
            }
            crossings.sort_by(|&(n1, d1), &(n2, d2)| (n1 * d2).cmp(&(n2 * d1)));
            for pair in crossings.chunks(2) {
                if let [(n0, d0), (n1, d1)] = *pair {
                    let first = first_at_or_after(n0, d0);
                    self.span(first, last_at_or_before(n1, d1), row, tile)?;
                }
            }
        }
        Ok(())
    }

    /// Every tile whose centre is within `width / 2` of the line, boundary included. A single
    /// point counts as a zero-length segment.
    pub(crate) fn line(
        &mut self,
        points: &[Raw],
        width: Fx,
        tile: Tile,
    ) -> Result<(), ImportError> {
        let w = i128::from(width.raw().max(0));
        let r = (w + 1) / 2;
        let segments: Vec<(Raw, Raw)> = match points {
            [p] => vec![(*p, *p)],
            _ => points.windows(2).map(|s| (s[0], s[1])).collect(),
        };
        // Every segment's rows times its candidate columns per row, charged before any work.
        let work = segments.iter().map(|&(a, b)| {
            let (dx, dy) = (
                (i128::from(b[0]) - i128::from(a[0])).abs(),
                (i128::from(b[1]) - i128::from(a[1])).abs(),
            );
            let rows = (dy + 2 * r) / UNIT + 2;
            let across = match dy {
                0 => (dx + 2 * r) / UNIT,
                _ => (dx * (2 * r + 2 * UNIT)) / (dy * UNIT) + 2 * r / UNIT,
            };
            rows * (across + 4)
        });
        self.charge(work.sum())?;
        for (a, b) in segments {
            let [ax, ay, bx, by] = [a[0], a[1], b[0], b[1]].map(i128::from);
            let (dx, dy) = (bx - ax, by - ay);
            let len2 = dx * dx + dy * dy;
            for row in first_at_or_after(ay.min(by) - r, 1)..=last_at_or_before(ay.max(by) + r, 1) {
                let y = centre(row);
                // Candidate columns: the segment's x over y within r of the row, widened by r.
                let (mut x0, mut x1) = (ax.min(bx), ax.max(bx));
                if dy != 0 {
                    let clip = |v: i128| v.clamp(ay.min(by), ay.max(by));
                    let xs = [clip(y - r), clip(y + r)].map(|at| {
                        let (n, d) = (ax * dy + (at - ay) * dx, dy);
                        let (n, d) = if d < 0 { (-n, -d) } else { (n, d) };
                        (floor_div(n, d), ceil_div(n, d))
                    });
                    (x0, x1) = (xs[0].0.min(xs[1].0), xs[0].1.max(xs[1].1));
                }
                for x in first_at_or_after(x0 - r, 1)..=last_at_or_before(x1 + r, 1) {
                    let (px, py) = (centre(x) - ax, y - ay);
                    let dot = px * dx + py * dy;
                    let near = |qx: i128, qy: i128| 4 * (qx * qx + qy * qy) <= w * w;
                    let inside = if len2 == 0 || dot <= 0 {
                        near(px, py)
                    } else if dot >= len2 {
                        near(centre(x) - bx, y - by)
                    } else {
                        let cross = (px * dy - py * dx).unsigned_abs();
                        square_at_most(2 * cross, w as u128, (w * len2) as u128)
                    };
                    if inside {
                        self.fill(x, x, row, tile)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// The tiles grouped into chunks, unset tiles empty.
    pub(crate) fn chunks(self) -> BTreeMap<ChunkCoord, Chunk> {
        self.chunks
    }
}
