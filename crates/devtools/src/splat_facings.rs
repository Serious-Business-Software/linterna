//! Which way each splat of a cloud faces, for the light of a game: along its thinnest axis, evened out with its
//! neighbours, since the splats of a scan are not as orderly as what it shows.

use crate::models3d_qem::dot3;
use crate::splat_convert::exp;
use crate::splat_near::BoxTree;
use assets3d::{SPLATS_IN_BLOCK, Splat3d, SplatCloudAsset3d, SplatFacing3d};
use rayon::prelude::*;

/// How many neighbours a splat is evened out with, itself among them.
const NEIGHBOURS: usize = 16;

/// Three numbers on the diagonal of a matrix that is the same across it, then xy, xz and yz.
type Spread = [f64; 6];

/// Where each splat of a cloud is.
pub(crate) fn places(cloud: &SplatCloudAsset3d) -> Vec<[f64; 3]> {
    let place = |(i, s): (usize, &Splat3d)| {
        let block = cloud.blocks[i / SPLATS_IN_BLOCK];
        let step = f64::from(f32::from_bits(block.step));
        [0, 1, 2].map(|n| f64::from(f32::from_bits(block.origin[n])) + step * f64::from(s.place[n]))
    };
    cloud.splats.iter().enumerate().map(place).collect()
}

/// The thinnest axis of a splat, and from 0 for a ball to 1 for a disc how flat it is.
fn thinnest(s: &Splat3d) -> ([f64; 3], f64) {
    let thin = (0..3).fold(0, |a, k| if s.size[k] < s.size[a] { k } else { a });
    let mut size = s.size.map(f64::from);
    size.sort_by(f64::total_cmp);
    // The sizes are logarithms, of which 16 are a factor of e, and this is the square of a share.
    let flat = 1.0 - exp((size[0] - size[1]) / 8.0);
    let part = std::f64::consts::FRAC_1_SQRT_2 / 127.0;
    let mut q = [0.0; 4];
    let left = usize::from(s.left_out.min(3));
    let kept = (0..4).filter(|&n| n != left).zip(s.turn);
    kept.for_each(|(n, v)| q[n] = (f64::from(v) - 128.0) * part);
    q[left] = (1.0 - q.iter().map(|v| v * v).sum::<f64>()).max(0.0).sqrt();
    let [x, y, z, w] = q;
    let axis = match thin {
        0 => [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y + z * w),
            2.0 * (x * z - y * w),
        ],
        1 => [
            2.0 * (x * y - z * w),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z + x * w),
        ],
        _ => [
            2.0 * (x * z + y * w),
            2.0 * (y * z - x * w),
            1.0 - 2.0 * (x * x + y * y),
        ],
    };
    (axis, flat)
}

/// The direction in which `m` is longest, how long, and how long the second one is (Jacobi's method).
fn longest(m: Spread) -> ([f64; 3], [f64; 2]) {
    let [a, b, c, d, e, f] = m;
    let mut m = [[a, d, e], [d, b, f], [e, f, c]];
    let mut turn = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for (p, q) in [(0, 1), (0, 2), (1, 2)].into_iter().cycle().take(24) {
        if m[p][q] == 0.0 {
            continue;
        }
        let half = (m[q][q] - m[p][p]) / (2.0 * m[p][q]);
        let sign = if half < 0.0 { -1.0 } else { 1.0 };
        let t = sign / (half * sign + (half * half + 1.0).sqrt());
        let cos = 1.0 / (t * t + 1.0).sqrt();
        let sin = t * cos;
        for row in m.iter_mut().chain(&mut turn) {
            (row[p], row[q]) = (cos * row[p] - sin * row[q], sin * row[p] + cos * row[q]);
        }
        let (up, down) = (m[p], m[q]);
        m[p] = [0, 1, 2].map(|k| cos * up[k] - sin * down[k]);
        m[q] = [0, 1, 2].map(|k| sin * up[k] + cos * down[k]);
        (m[p][q], m[q][p]) = (0.0, 0.0);
    }
    let mut order = [0, 1, 2];
    order.sort_by(|&a, &b| m[b][b].total_cmp(&m[a][a]));
    let first = order[0];
    let lengths = [m[first][first], m[order[1]][order[1]]];
    ([0, 1, 2].map(|k| turn[k][first]), lengths)
}

/// The direction on an octahedron whose lower half is folded over the upper one.
fn fold(n: [f64; 3]) -> [u8; 2] {
    let sum = n[0].abs() + n[1].abs() + n[2].abs();
    let [x, y] = [n[0] / sum, n[1] / sum];
    let [x, y] = match n[2] < 0.0 {
        true => [(1.0 - y.abs()).copysign(x), (1.0 - x.abs()).copysign(y)],
        false => [x, y],
    };
    [x, y].map(|v| (128.0 + (v * 127.0).round()) as u8)
}

/// Which way every splat of a cloud faces.
pub fn facings(cloud: &SplatCloudAsset3d) -> Vec<SplatFacing3d> {
    let seen: Vec<usize> = (0..cloud.splats.len())
        .filter(|&i| cloud.splats[i].color[3] > 0)
        .collect();
    let all = places(cloud);
    let at: Vec<[f64; 3]> = seen.iter().map(|&i| all[i]).collect();
    let flat: Vec<_> = seen.iter().map(|&i| thinnest(&cloud.splats[i])).collect();
    let tree = BoxTree::new(at.iter().map(|&p| [p; 2]).collect());
    let one = |me: usize| {
        let square = |i: usize| {
            let off = [0, 1, 2].map(|k| at[i][k] - at[me][k]);
            dot3(off, off)
        };
        let near = tree.nearest(at[me], NEIGHBOURS, square);
        let reach = near.last().map_or(0.0, |n| n.0).max(f64::MIN_POSITIVE);
        let (mut spread, mut total) = ([0.0; 6], 0.0);
        for (d, i) in near {
            let solid = f64::from(cloud.splats[seen[i]].color[3]);
            // It counts itself also where all the others are as far away as the farthest.
            let share = solid * (1.0 - d / reach);
            let (n, flat) = flat[i];
            let parts = [
                n[0] * n[0],
                n[1] * n[1],
                n[2] * n[2],
                n[0] * n[1],
                n[0] * n[2],
                n[1] * n[2],
            ];
            spread = std::array::from_fn(|k| spread[k] + share * flat * parts[k]);
            total += share;
        }
        let (n, [first, second]) = longest(spread);
        let sure = ((first - second) / total).clamp(0.0, 1.0);
        SplatFacing3d {
            around: fold(n),
            sure: (sure * 255.0).round() as u8,
        }
    };
    let found: Vec<SplatFacing3d> = (0..seen.len()).into_par_iter().map(one).collect();
    let mut out = vec![SplatFacing3d::default(); cloud.splats.len()];
    seen.into_iter().zip(found).for_each(|(i, f)| out[i] = f);
    out
}
