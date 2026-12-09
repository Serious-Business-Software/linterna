//! Lines, line of sight and field of view on hex maps.

use crate::hex::sat;
use crate::{Hex, HexGrid, Tile, TileMap};

impl Hex {
    /// The cells on the straight line from `self` to `other`, both included: one per step, each
    /// a neighbour of the last. Where the line runs exactly along an edge it takes the cell a
    /// fixed tiny nudge favours, so the line from `other` back to `self` is this one reversed.
    pub fn line_to(self, other: Hex) -> Vec<Hex> {
        self.nudged_line(other, 1)
    }

    /// The line with the cube nudge `sign * (1, 2, -3)` times an infinitesimal.
    fn nudged_line(self, other: Hex, sign: i128) -> Vec<Hex> {
        let n = i128::from(self.distance(other));
        if n == 0 {
            return vec![self];
        }
        let start = cube(self);
        let delta = [0, 1, 2].map(|axis| cube(other)[axis] - start[axis]);
        let nudge = [sign, 2 * sign, -3 * sign];
        (0..=n)
            .map(|i| {
                let at = [0, 1, 2].map(|axis| start[axis] * n + delta[axis] * i);
                round_nudged(at, n, nudge)
            })
            .collect()
    }
}

fn cube(hex: Hex) -> [i128; 3] {
    let (q, r) = (i128::from(hex.q), i128::from(hex.r));
    [q, r, -q - r]
}

/// Rounds the cube point `at / n` plus `nudge` infinitesimals to the nearest cell. The nudges
/// differ in size on every axis, so no rounding or comparison is ever a tie.
fn round_nudged(at: [i128; 3], n: i128, nudge: [i128; 3]) -> Hex {
    let mut rounded = [0i128; 3];
    // How far each axis moved, as (whole part over `n`, infinitesimal part).
    let mut moved = [(0i128, 0i128); 3];
    for axis in 0..3 {
        let twice = 2 * at[axis] + n;
        let mut k = twice.div_euclid(2 * n);
        if twice.rem_euclid(2 * n) == 0 && nudge[axis] < 0 {
            k -= 1;
        }
        let v = at[axis] - k * n;
        moved[axis] = match v.signum() {
            1 => (v, nudge[axis]),
            -1 => (-v, -nudge[axis]),
            _ => (0, nudge[axis].abs()),
        };
        rounded[axis] = k;
    }
    let [q, r, s] = rounded;
    let (q, r) = if moved[0] > moved[1] && moved[0] > moved[2] {
        (-r - s, r)
    } else if moved[1] > moved[2] {
        (q, -q - s)
    } else {
        (q, r)
    };
    Hex::new(sat_i128(q), sat_i128(r))
}

fn sat_i128(v: i128) -> i32 {
    sat(v.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64)
}

/// Whether `from` and `to` see each other: some line between them, nudged either way where it
/// runs along an edge, crosses no cell `opaque` reports, not counting the two ends. It is
/// symmetric, so if one sees the other the other sees it, and a wall itself can be seen.
pub fn hex_line_of_sight(
    map: &TileMap,
    grid: HexGrid,
    from: Hex,
    to: Hex,
    opaque: &impl Fn(Tile) -> bool,
) -> bool {
    [1, -1].into_iter().any(|sign| {
        let line = from.nudged_line(to, sign);
        let inner = line.get(1..line.len().saturating_sub(1)).unwrap_or(&[]);
        inner
            .iter()
            .all(|&hex| !opaque(map.get(grid.to_offset(hex))))
    })
}

/// Every cell within `radius` steps of `eye` that has [`hex_line_of_sight`] to it, the eye
/// included, in ascending `q`, then `r` (so [`slice::binary_search`] works on it). Opaque cells
/// can be seen and hide what is behind them. The cost grows with the cube of the radius.
pub fn hex_visible(
    map: &TileMap,
    grid: HexGrid,
    eye: Hex,
    radius: u32,
    opaque: &impl Fn(Tile) -> bool,
) -> Vec<Hex> {
    eye.within(radius)
        .into_iter()
        .filter(|&hex| hex_line_of_sight(map, grid, eye, hex, opaque))
        .collect()
}
