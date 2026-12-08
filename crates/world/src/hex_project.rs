//! Where hex cells draw, and which cell holds a draw point.

use fixed::WorldPos;

use crate::coords::{raw_pos, world_pos};
use crate::{Hex, HexGrid, HexOrientation, TileCoord};

impl HexGrid {
    /// The draw position of `hex`'s centre. Cell `(0, 0)` is centred on the origin and rows
    /// (pointy top) or `r` (flat top) run down the screen, as in Tiled. Pointy: `x = width *
    /// (q + r / 2)`, `y = -r * (height + side) / 2`. Flat: `x = q * (width + side) / 2`,
    /// `y = -height * (r + q / 2)`.
    pub fn center(self, hex: Hex) -> WorldPos {
        world_pos(self.center_raw(hex).map(clamp_i64))
    }

    /// The draw position of the centre of the cell stored at `at`.
    pub fn tile_center(self, at: TileCoord) -> WorldPos {
        self.center(self.from_offset(at))
    }

    /// The six corners of `hex`, counter-clockwise from the first at or above east: pointy
    /// cells start at the upper right corner, flat cells at the right one. Edge `k`, from
    /// corner `k` to corner `k + 1`, is shared with neighbour `(k + 1) % 6`.
    pub fn corners(self, hex: Hex) -> [WorldPos; 6] {
        let [cx, cy] = self.center_raw(hex);
        let [w, h, s] = self.sizes().map(|v| v / 2);
        let around = match self.orientation() {
            HexOrientation::PointyTop => [[w, s], [0, h], [-w, s], [-w, -s], [0, -h], [w, -s]],
            HexOrientation::FlatTop => [[w, 0], [s, h], [-s, h], [-w, 0], [-s, -h], [s, -h]],
        };
        around.map(|[dx, dy]| world_pos([cx + dx, cy + dy].map(clamp_i64)))
    }

    /// The cell whose hexagon holds the draw point `draw`, as for a pointer. Exact to the raw
    /// unit for any side length; a point on a shared edge or corner goes to the first holding
    /// cell of the nearest centre, then its neighbours in [`Hex::DIRECTIONS`] order.
    pub fn hex_at(self, draw: WorldPos) -> Hex {
        let [x, y] = raw_pos(draw).map(i128::from);
        let [w, h, s] = self.sizes();
        // The nearest centre of the lattice, as fractional axial coordinates over `den`.
        let (q, r, den) = match self.orientation() {
            HexOrientation::PointyTop => (x * (h + s) + y * w, -2 * y * w, w * (h + s)),
            HexOrientation::FlatTop => (2 * x * h, -y * (w + s) - x * h, h * (w + s)),
        };
        let guess = cube_round(q, r, den);
        std::iter::once(guess)
            .chain(guess.neighbors())
            .find(|&hex| self.holds(hex, [x, y]))
            .unwrap_or(guess)
    }

    /// The stored column and row of the cell holding `draw`.
    pub fn tile_at(self, draw: WorldPos) -> TileCoord {
        self.to_offset(self.hex_at(draw))
    }

    /// Width, height and side as raw `i128`.
    fn sizes(self) -> [i128; 3] {
        [self.width(), self.height(), self.side()].map(|v| i128::from(v.raw()))
    }

    fn center_raw(self, hex: Hex) -> [i128; 2] {
        let [w, h, s] = self.sizes();
        let (q, r) = (i128::from(hex.q), i128::from(hex.r));
        match self.orientation() {
            HexOrientation::PointyTop => [
                (w * (2 * q + r)).div_euclid(2),
                (-r * (h + s)).div_euclid(2),
            ],
            HexOrientation::FlatTop => [
                (q * (w + s)).div_euclid(2),
                (-h * (2 * r + q)).div_euclid(2),
            ],
        }
    }

    /// Whether `hex`'s hexagon, edges included, holds the raw draw point `at`.
    fn holds(self, hex: Hex, at: [i128; 2]) -> bool {
        let [cx, cy] = self.center_raw(hex);
        let [w, h, s] = self.sizes();
        let (dx, dy) = ((at[0] - cx).abs(), (at[1] - cy).abs());
        // Across the long axis the cell is `short` wide; along it, it narrows linearly from
        // `long` at the centre line to `side` at the edge.
        let (across, along, short, long) = match self.orientation() {
            HexOrientation::PointyTop => (dx, dy, w, h),
            HexOrientation::FlatTop => (dy, dx, h, w),
        };
        2 * across <= short && 2 * short * along <= long * short - 2 * (long - s) * across
    }
}

/// Rounds the fractional cube position `(q, r, -q - r) / den` to the nearest cell.
fn cube_round(q: i128, r: i128, den: i128) -> Hex {
    let s = -q - r;
    let round = |n: i128| (2 * n + den).div_euclid(2 * den);
    let (mut rq, mut rr, rs) = (round(q), round(r), round(s));
    let (dq, dr, ds) = (
        (q - rq * den).abs(),
        (r - rr * den).abs(),
        (s - rs * den).abs(),
    );
    if dq > dr && dq > ds {
        rq = -rr - rs;
    } else if dr > ds {
        rr = -rq - rs;
    }
    Hex::new(clamp_i32(rq), clamp_i32(rr))
}

fn clamp_i64(v: i128) -> i64 {
    v.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
}

fn clamp_i32(v: i128) -> i32 {
    v.clamp(i128::from(i32::MIN), i128::from(i32::MAX)) as i32
}
