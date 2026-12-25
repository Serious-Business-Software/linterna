//! Listener-relative 3D spatial falloff and azimuth stereo panning.

use crate::spatial::Falloff;
use fixed::{Fx, QuatFx, WorldPos3};

/// Computes `(gain, pan)` for a 3D sound source relative to `(listener_pos, listener_rot)`.
/// Returns `None` when the 3D distance meets or exceeds `falloff.outer`.
pub fn spatial_gain_and_pan_3d(
    listener_pos: WorldPos3,
    listener_rot: QuatFx,
    source_pos: WorldPos3,
    falloff: Falloff,
) -> Option<(f32, f32)> {
    let d = listener_pos.delta_raw(source_pos);
    let units = u128::from(Fx::ONE.raw() as u32);
    let inner = u128::from(falloff.inner) * units;
    let outer = u128::from(falloff.outer) * units;
    let dist_sq = u128::from(d[0].unsigned_abs()).pow(2)
        + u128::from(d[1].unsigned_abs()).pow(2)
        + u128::from(d[2].unsigned_abs()).pow(2);
    if dist_sq >= outer * outer {
        return None;
    }
    let gain = if dist_sq <= inner * inner {
        1.0
    } else {
        let dist = dist_sq.isqrt();
        let g_raw = (outer - dist) * units / (outer - inner);
        g_raw as f32 / units as f32
    };
    let [qx, qy, qz, qw] = listener_rot
        .conjugate()
        .components_q30()
        .map(|c| c as f64 / f64::from(1u32 << 30));
    let v = [d[0] as f64, d[1] as f64, d[2] as f64];
    let tx = 2.0 * (qy * v[2] - qz * v[1]);
    let ty = 2.0 * (qz * v[0] - qx * v[2]);
    let tz = 2.0 * (qx * v[1] - qy * v[0]);
    let lx = v[0] + qw * tx + (qy * tz - qz * ty);
    let ly = v[1] + qw * ty + (qz * tx - qx * tz);
    let lz = v[2] + qw * tz + (qx * ty - qy * tx);
    let horiz = lx.hypot(lz);
    let eps = (1e-3 * units as f64).max(ly.abs() * 1e-4);
    let pan = if horiz <= eps {
        0.0
    } else {
        (lx / horiz).clamp(-1.0, 1.0) as f32
    };
    Some((gain, pan))
}
