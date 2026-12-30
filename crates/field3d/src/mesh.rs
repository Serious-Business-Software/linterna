//! A shape as a mesh, made once: a prop to draw, or something to collide with.

use crate::def::CellSize3;
use crate::shape::Shape3;
use core::fmt;

/// Why a shape could not be made into a mesh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ShapeError3 {
    /// The shape has no end, as `ground` and `hills` have not. Intersect it with a block.
    Endless,
    /// The shape reaches farther than 16,384 metres from the zero point.
    TooFar,
    /// It would take more than [`Shape3::MOST_MESH_CELLS`] cells along a side.
    TooLarge([u32; 3]),
}

impl fmt::Display for ShapeError3 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ShapeError3::Endless => f.write_str(
                "the shape has no end, so it cannot be a mesh: intersect it with a block",
            ),
            ShapeError3::TooFar => {
                f.write_str("a shape must lie within 16384 metres of the zero point to be a mesh")
            }
            ShapeError3::TooLarge(got) => write!(
                f,
                "a mesh of this shape takes {got:?} cells, at most {} each way: use larger cells",
                Shape3::MOST_MESH_CELLS
            ),
        }
    }
}

impl core::error::Error for ShapeError3 {}

/// The grid over a shape: a sample in every corner of a cell, and a layer of cells of air around everything solid.
struct Grid {
    cells: [usize; 3],
}

impl Grid {
    fn over(shape: &Shape3, cell: CellSize3) -> Result<Grid, ShapeError3> {
        let shift = cell.shift();
        let [low, high] = shape.raw_bounds().ok_or(ShapeError3::Endless)?;
        if low.iter().chain(&high).any(|v| v.abs() > 1 << 30) {
            return Err(ShapeError3::TooFar);
        }
        let low = low.map(|v| (v >> shift) - 1);
        let cells = [0, 1, 2].map(|i| ((high[i] >> shift) + 2 - low[i]) as usize);
        if cells.iter().any(|n| *n > Shape3::MOST_MESH_CELLS as usize) {
            return Err(ShapeError3::TooLarge(cells.map(|n| n as u32)));
        }
        Ok(Grid { cells })
    }
}

impl Shape3 {
    /// The most cells that a mesh takes along a side.
    pub const MOST_MESH_CELLS: u32 = 256;

    /// How many cells a mesh of the shape takes each way, or why it cannot be one. It answers at once, without making it.
    pub fn mesh_cells(&self, cell: CellSize3) -> Result<[u32; 3], ShapeError3> {
        Ok(Grid::over(self, cell)?.cells.map(|n| n as u32))
    }
}
