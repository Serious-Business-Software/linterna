//! Q-tangent packing and CPU verification decode matching the spec §5.3 WGSL formula.

const MIN_QW: f32 = 1.0 / 32767.0;

fn finite_or_zero(x: f32) -> f32 {
    if x.is_finite() { x } else { 0.0 }
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm_or(v: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    let f = v.map(finite_or_zero);
    let len_sq = dot3(f, f);
    if len_sq.is_finite() && len_sq > 1e-16 {
        let inv = 1.0 / len_sq.sqrt();
        f.map(|c| c * inv)
    } else {
        fallback
    }
}

/// Converts right-handed orthonormal rotation matrix columns `[T, B_rh, N]` to a unit
/// quaternion using Shepperd's branch selection (unscaled numerator normalized once).
fn frame_to_quat(t: [f32; 3], b: [f32; 3], n: [f32; 3]) -> [f32; 4] {
    let trace = t[0] + b[1] + n[2];
    let q = if trace > 0.0 {
        [b[2] - n[1], n[0] - t[2], t[1] - b[0], trace + 1.0]
    } else if t[0] >= b[1] && t[0] >= n[2] {
        [
            1.0 + t[0] - b[1] - n[2],
            b[0] + t[1],
            n[0] + t[2],
            b[2] - n[1],
        ]
    } else if b[1] >= n[2] {
        [
            b[0] + t[1],
            1.0 + b[1] - t[0] - n[2],
            n[1] + b[2],
            n[0] - t[2],
        ]
    } else {
        [
            n[0] + t[2],
            n[1] + b[2],
            1.0 + n[2] - t[0] - b[1],
            t[1] - b[0],
        ]
    };
    let len_sq = q.iter().map(|c| c * c).sum::<f32>();
    if len_sq > 0.0 {
        let inv = 1.0 / len_sq.sqrt();
        q.map(|c| c * inv)
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}

/// Encodes an orthonormal `(T, B_rh, N)` tangent frame and handedness sign (`tangent[3]`)
/// as a signed-normalized 16-bit Q-tangent matching spec §5.3 WGSL decode.
///
/// Forces `|q.w| >= 1/32767` with exact sign so 180-degree rotations never flip handedness.
pub fn encode_qtangent(normal: [f32; 3], tangent: [f32; 4]) -> [i16; 4] {
    let n = norm_or(normal, [0.0, 0.0, 1.0]);
    let raw_t = [tangent[0], tangent[1], tangent[2]].map(finite_or_zero);
    let proj = dot3(n, raw_t);
    let t_ortho = [
        raw_t[0] - n[0] * proj,
        raw_t[1] - n[1] * proj,
        raw_t[2] - n[2] * proj,
    ];
    let perp = if n[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let t = norm_or(t_ortho, norm_or(cross3(perp, n), [1.0, 0.0, 0.0]));
    let b = cross3(n, t);

    let mut q = frame_to_quat(t, b, n);
    let mirrored = tangent[3].is_finite() && tangent[3] < 0.0;
    if (q[3] < 0.0) != mirrored {
        q = q.map(|c| -c);
    }
    if q[3].abs() < MIN_QW {
        let xyz_len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt();
        let xyz_scale = if xyz_len > 1e-12 {
            (1.0 - MIN_QW * MIN_QW).max(0.0).sqrt() / xyz_len
        } else {
            0.0
        };
        let w = if mirrored { -MIN_QW } else { MIN_QW };
        q = [q[0] * xyz_scale, q[1] * xyz_scale, q[2] * xyz_scale, w];
    }

    let mut out = q.map(|c| (c.clamp(-1.0, 1.0) * 32767.0).round() as i16);
    if mirrored {
        out[3] = out[3].min(-1);
    } else {
        out[3] = out[3].max(1);
    }
    out
}

/// CPU mirror of the spec §5.3 WGSL Q-tangent decoder for verification and testing.
pub fn decode_qtangent_cpu(q: [i16; 4]) -> ([f32; 3], [f32; 4]) {
    let qf = q.map(|c| (f32::from(c) / 32767.0).clamp(-1.0, 1.0));
    let len = qf.iter().map(|c| c * c).sum::<f32>().sqrt();
    let [x, y, z, w] = if len > 0.0 {
        qf.map(|c| c / len)
    } else {
        [0.0, 0.0, 0.0, 1.0]
    };
    let n = [
        2.0 * (x * z + w * y),
        2.0 * (y * z - w * x),
        1.0 - 2.0 * (x * x + y * y),
    ];
    let t = [
        1.0 - 2.0 * (y * y + z * z),
        2.0 * (x * y + w * z),
        2.0 * (x * z - w * y),
    ];
    let handedness = if qf[3] >= 0.0 { 1.0 } else { -1.0 };
    (n, [t[0], t[1], t[2], handedness])
}
