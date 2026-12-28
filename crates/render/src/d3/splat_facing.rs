//! Which way a splat faces when its pack does not say: along its thinnest axis.

use assets3d::{Splat3d, SplatFacing3d};
use std::f32::consts::FRAC_1_SQRT_2;

/// The way a splat faces, and how sure that is: a disc faces one way, a ball none.
pub fn facing(splat: &Splat3d) -> SplatFacing3d {
    let [a, b, c] = splat.size;
    let thin = match (a <= b && a <= c, b <= c) {
        (true, _) => 0,
        (_, true) => 1,
        _ => 2,
    };
    let mut sizes = splat.size;
    sizes.sort_unstable();
    // How thick it is for its second width: the packed sizes are logarithms, of which 16 are a factor of e.
    let thick = (f32::from(sizes[0]) - f32::from(sizes[1])) / 8.0;
    let sure = 1.0 - thick.exp();
    let n = axis(splat, thin);
    // Onto an octahedron, whose lower half is folded over the upper one.
    let sum = n[0].abs() + n[1].abs() + n[2].abs();
    let [x, y] = [n[0] / sum, n[1] / sum];
    let [x, y] = match n[2] < 0.0 {
        true => [(1.0 - y.abs()).copysign(x), (1.0 - x.abs()).copysign(y)],
        false => [x, y],
    };
    SplatFacing3d {
        around: [x, y].map(|v| ((v * 127.0).round() + 128.0) as u8),
        sure: (sure * 255.0).round() as u8,
    }
}

/// One of a splat's axes, as the shader reads its turn.
fn axis(splat: &Splat3d, which: usize) -> [f32; 3] {
    let three = splat
        .turn
        .map(|v| (f32::from(v) - 128.0) / 127.0 * FRAC_1_SQRT_2);
    let one = (1.0 - three.iter().map(|v| v * v).sum::<f32>())
        .max(0.0)
        .sqrt();
    let mut q = three.to_vec();
    q.insert(usize::from(splat.left_out.min(3)), one);
    let [x, y, z, w] = [q[0], q[1], q[2], q[3]];
    match which {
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
    }
}
