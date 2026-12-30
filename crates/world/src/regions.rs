//! Four-way flood fills and connected regions over a rectangle of a map.

use std::collections::VecDeque;

use crate::{CHUNK_SIZE, TileCoord, TileMap, TileRect};

/// The most tiles a flood fill or region search covers, bounding its memory.
pub const MAX_REGION_CELLS: u64 = 1 << 22;

const UNREACHED: u32 = u32::MAX;

/// Four-way step counts from one start tile to every open tile it reaches inside a rectangle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepField {
    area: TileRect,
    steps: Vec<u32>,
    reached: usize,
}

impl StepField {
    /// The fewest four-way steps from the start to `at`, or `None` when it was not reached.
    pub fn steps(&self, at: TileCoord) -> Option<u32> {
        let steps = self.steps[cell(self.area, at)?];
        (steps != UNREACHED).then_some(steps)
    }

    /// Every reached tile with its steps, row by row from the top of the area.
    pub fn reached(&self) -> impl Iterator<Item = (TileCoord, u32)> + '_ {
        self.steps
            .iter()
            .enumerate()
            .filter(|&(_, &steps)| steps != UNREACHED)
            .map(|(i, &steps)| (coord(self.area, i), steps))
    }

    /// How many tiles were reached, the start included.
    pub fn len(&self) -> usize {
        self.reached
    }

    /// Whether nothing was reached, because the start was solid or outside the area.
    pub fn is_empty(&self) -> bool {
        self.reached == 0
    }
}

impl TileMap {
    /// Flood fills the open (not solid) tiles four-way from `start`, staying inside `area`.
    ///
    /// # Panics
    ///
    /// When `area` holds more than `MAX_REGION_CELLS` tiles.
    pub fn reachable(&self, start: TileCoord, area: TileRect) -> StepField {
        let open = open_cells(self, area);
        let mut steps = vec![UNREACHED; open.len()];
        let reached = match cell(area, start) {
            Some(i) if open[i] => {
                let mut seen = vec![false; open.len()];
                fill(area, &open, &mut seen, i, |j, n| steps[j] = n)
            }
            _ => 0,
        };
        StepField {
            area,
            steps,
            reached,
        }
    }

    /// Splits the open tiles of `area` into four-way connected regions. Regions are ordered
    /// by their first tile and each lists its tiles row by row from the top of the area.
    ///
    /// # Panics
    ///
    /// When `area` holds more than `MAX_REGION_CELLS` tiles.
    pub fn regions(&self, area: TileRect) -> Vec<Vec<TileCoord>> {
        let open = open_cells(self, area);
        let mut region = vec![usize::MAX; open.len()];
        let mut seen = vec![false; open.len()];
        let mut regions: Vec<Vec<TileCoord>> = Vec::new();
        for i in 0..open.len() {
            if open[i] && !seen[i] {
                let id = regions.len();
                fill(area, &open, &mut seen, i, |j, _| region[j] = id);
                regions.push(Vec::new());
            }
            if let Some(&id) = region.get(i).filter(|&&id| id != usize::MAX) {
                regions[id].push(coord(area, i));
            }
        }
        regions
    }
}

/// Breadth-first fill from cell `start` over cells not yet `seen`, calling `visit` once per
/// reached cell with its steps. Returns how many cells were reached.
fn fill(
    area: TileRect,
    open: &[bool],
    seen: &mut [bool],
    start: usize,
    mut visit: impl FnMut(usize, u32),
) -> usize {
    let width = area.size[0] as usize;
    let mut queue = VecDeque::from([(start, 0u32)]);
    seen[start] = true;
    let mut count = 0;
    while let Some((i, n)) = queue.pop_front() {
        visit(i, n);
        count += 1;
        let (x, y) = (i % width, i / width);
        let near = [
            (x + 1 < width).then(|| i + 1),
            (x > 0).then(|| i - 1),
            (i + width < open.len()).then(|| i + width),
            (y > 0).then(|| i - width),
        ];
        for j in near.into_iter().flatten() {
            if open[j] && !seen[j] {
                seen[j] = true;
                queue.push_back((j, n + 1));
            }
        }
    }
    count
}

/// Whether each cell of `area` is open, row by row. Cells past the edge of the tile space
/// count as solid.
fn open_cells(map: &TileMap, area: TileRect) -> Vec<bool> {
    let cells = u64::from(area.size[0]) * u64::from(area.size[1]);
    assert!(
        cells <= MAX_REGION_CELLS,
        "a region area holds at most {MAX_REGION_CELLS} tiles, got {cells}"
    );
    let mut open = vec![false; cells as usize];
    if cells == 0 {
        return open;
    }
    let [width, height] = area.size.map(|n| n as usize);
    // Each chunk is borrowed once. Clip the first and last rows and
    // columns to the rectangle, leaving out-of-space cells solid.
    let mut y = 0;
    while y < height {
        let Some(first) = at(area, y * width) else {
            break;
        };
        let top = usize::from(first.split().1[1]);
        let rows = (CHUNK_SIZE - top).min(height - y);
        let mut x = 0;
        while x < width {
            let Some(origin) = at(area, y * width + x) else {
                break;
            };
            let (chunk, [local_x, _]) = origin.split();
            let left = usize::from(local_x);
            let cols = (CHUNK_SIZE - left).min(width - x);
            map.read_chunk(chunk, |data| {
                for row in 0..rows {
                    let start = (y + row) * width + x;
                    let tiles = &data.tiles[top + row][left..left + cols];
                    for (dst, tile) in open[start..start + cols].iter_mut().zip(tiles) {
                        *dst = !tile.solid;
                    }
                }
            });
            x += cols;
        }
        y += rows;
    }
    open
}

fn at(area: TileRect, i: usize) -> Option<TileCoord> {
    let width = area.size[0] as usize;
    let x = i64::from(area.min.x) + (i % width) as i64;
    let y = i64::from(area.min.y) + (i / width) as i64;
    Some(TileCoord {
        x: i32::try_from(x).ok()?,
        y: i32::try_from(y).ok()?,
    })
}

fn coord(area: TileRect, i: usize) -> TileCoord {
    at(area, i).expect("reached cells are inside the tile space")
}

fn cell(area: TileRect, at: TileCoord) -> Option<usize> {
    area.contains(at).then(|| {
        let x = area.min.x.abs_diff(at.x) as usize;
        let y = area.min.y.abs_diff(at.y) as usize;
        y * area.size[0] as usize + x
    })
}
