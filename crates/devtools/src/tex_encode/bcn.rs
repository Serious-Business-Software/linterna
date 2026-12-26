//! Pure-Rust deterministic BC1, BC3, BC4, and BC5 block encoders.

use rayon::prelude::{IndexedParallelIterator, ParallelIterator, ParallelSliceMut};

fn clamped_idx(w: u32, h: u32, bx: usize, by: usize, dx: usize, dy: usize) -> usize {
    (by * 4 + dy).min(h as usize - 1) * w as usize + (bx * 4 + dx).min(w as usize - 1)
}

fn extract_rgba(src: &[u8], w: u32, h: u32, bx: usize, by: usize) -> [[u8; 4]; 16] {
    core::array::from_fn(|i| {
        let off = clamped_idx(w, h, bx, by, i % 4, i / 4) * 4;
        [src[off], src[off + 1], src[off + 2], src[off + 3]]
    })
}

fn extract_ch(
    src: &[u8],
    w: u32,
    h: u32,
    bx: usize,
    by: usize,
    stride: usize,
    ch: usize,
) -> [u8; 16] {
    core::array::from_fn(|i| src[clamped_idx(w, h, bx, by, i % 4, i / 4) * stride + ch])
}

fn pack_565(v: [f32; 3]) -> u16 {
    let q = |x: f32, m: u16| (u16::from((x.clamp(0.0, 255.0) + 0.5) as u8) * m + 127) / 255;
    (q(v[0], 31) << 11) | (q(v[1], 63) << 5) | q(v[2], 31)
}

fn unpack_565(c: u16) -> [u8; 3] {
    let (r, g, b) = (
        ((c >> 11) & 31) as u8,
        ((c >> 5) & 63) as u8,
        (c & 31) as u8,
    );
    [
        (r << 3) | (r >> 2),
        (g << 2) | (g >> 4),
        (b << 3) | (b >> 2),
    ]
}

fn rgb_sq(a: [u8; 3], b: [u8; 3]) -> u32 {
    [0, 1, 2]
        .iter()
        .map(|&c| {
            let d = i32::from(a[c]) - i32::from(b[c]);
            (d * d) as u32
        })
        .sum()
}

fn fit_bc1(px: &[[u8; 4]; 16], mut c0: u16, mut c1: u16, is_punch: bool) -> (u64, [u8; 8]) {
    if (is_punch && c0 > c1) || (!is_punch && c0 < c1) {
        core::mem::swap(&mut c0, &mut c1);
    }
    let (p0, p1) = (unpack_565(c0), unpack_565(c1));
    let (pal, count) = if is_punch {
        let p2 = [0, 1, 2].map(|c| ((u16::from(p0[c]) + u16::from(p1[c])) / 2) as u8);
        ([p0, p1, p2, [0; 3]], 3)
    } else if c0 == c1 {
        ([p0; 4], 1)
    } else {
        let p2 = [0, 1, 2].map(|c| ((2 * u16::from(p0[c]) + u16::from(p1[c]) + 1) / 3) as u8);
        let p3 = [0, 1, 2].map(|c| ((u16::from(p0[c]) + 2 * u16::from(p1[c]) + 1) / 3) as u8);
        ([p0, p1, p2, p3], 4)
    };
    let (mut sse, mut bits) = (0u64, 0u32);
    for (i, p) in px.iter().enumerate() {
        if is_punch && p[3] < 128 {
            bits |= 3 << (i * 2);
            continue;
        }
        let rgb = [p[0], p[1], p[2]];
        let (mut k, mut best) = (0usize, rgb_sq(rgb, pal[0]));
        for (j, &cand) in pal.iter().enumerate().take(count).skip(1) {
            let d = rgb_sq(rgb, cand);
            if d < best {
                (best, k) = (d, j);
            }
        }
        sse += u64::from(best);
        bits |= (k as u32) << (i * 2);
    }
    let ([a, b], [c, d], [e, f, g, h]) = (c0.to_le_bytes(), c1.to_le_bytes(), bits.to_le_bytes());
    (sse, [a, b, c, d, e, f, g, h])
}

fn pca_endpoints(active: &[[f32; 3]], lo: [f32; 3], hi: [f32; 3]) -> (u16, u16) {
    let n = active.len() as f32;
    let avg = active
        .iter()
        .fold([0.0f32; 3], |s, p| [0, 1, 2].map(|c| s[c] + p[c]))
        .map(|v| v / n);
    let mut cov = [[0.0f32; 3]; 3];
    for p in active {
        let d = [0, 1, 2].map(|i| p[i] - avg[i]);
        for r in 0..3 {
            for c in 0..3 {
                cov[r][c] += d[r] * d[c];
            }
        }
    }
    let mul =
        |d: [f32; 3]| [0, 1, 2].map(|r| cov[r][0] * d[0] + cov[r][1] * d[1] + cov[r][2] * d[2]);
    let mut dir = [0, 1, 2].map(|i| hi[i] - lo[i]);
    for step in 0..6 {
        let mut v = mul(dir);
        let mut m = v[0].abs().max(v[1].abs()).max(v[2].abs());
        if m < 1e-6 && step == 0 {
            let norm =
                |c: usize| cov[0][c] * cov[0][c] + cov[1][c] * cov[1][c] + cov[2][c] * cov[2][c];
            let k = [0, 1, 2]
                .into_iter()
                .max_by(|&a, &b| norm(a).total_cmp(&norm(b)))
                .unwrap_or(0);
            v = mul([cov[0][k], cov[1][k], cov[2][k]]);
            m = v[0].abs().max(v[1].abs()).max(v[2].abs());
        }
        if m < 1e-6 {
            break;
        }
        dir = v.map(|x| x / m);
    }
    let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    if len < 1e-6 {
        return (pack_565(hi), pack_565(lo));
    }
    let u = dir.map(|x| x / len);
    let (mut t0, mut t1) = (f32::INFINITY, f32::NEG_INFINITY);
    for p in active {
        let t = (p[0] - avg[0]) * u[0] + (p[1] - avg[1]) * u[1] + (p[2] - avg[2]) * u[2];
        (t0, t1) = (t0.min(t), t1.max(t));
    }
    (
        pack_565([0, 1, 2].map(|i| avg[i] + u[i] * t1)),
        pack_565([0, 1, 2].map(|i| avg[i] + u[i] * t0)),
    )
}

fn encode_bc1_block(px: &[[u8; 4]; 16], punchthrough: bool) -> [u8; 8] {
    let is_punch = punchthrough && px.iter().any(|p| p[3] < 128);
    let (mut active, mut n, mut lo, mut hi) = ([[0.0f32; 3]; 16], 0, [255.0f32; 3], [0.0f32; 3]);
    for p in px {
        if is_punch && p[3] < 128 {
            continue;
        }
        let rgb = [f32::from(p[0]), f32::from(p[1]), f32::from(p[2])];
        active[n] = rgb;
        n += 1;
        for c in 0..3 {
            (lo[c], hi[c]) = (lo[c].min(rgb[c]), hi[c].max(rgb[c]));
        }
    }
    if n == 0 {
        return [0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF];
    }
    let (c_lo, c_hi) = (pack_565(lo), pack_565(hi));
    let mut best = fit_bc1(px, c_hi, c_lo, is_punch);
    if c_lo != c_hi && n > 1 && best.0 > 0 {
        let (p0, p1) = pca_endpoints(&active[..n], lo, hi);
        let cand = fit_bc1(px, p0, p1, is_punch);
        if cand.0 < best.0 {
            best = cand;
        }
    }
    best.1
}

fn fit_bc4(vals: &[u8; 16], a0: u8, a1: u8) -> (u64, [u8; 8]) {
    let (e0, e1) = (u16::from(a0), u16::from(a1));
    let pal = if a0 > a1 {
        let lerp = |k: u16| (((7 - k) * e0 + k * e1 + 3) / 7) as u8;
        [a0, a1, lerp(1), lerp(2), lerp(3), lerp(4), lerp(5), lerp(6)]
    } else {
        let lerp = |k: u16| (((5 - k) * e0 + k * e1 + 2) / 5) as u8;
        [a0, a1, lerp(1), lerp(2), lerp(3), lerp(4), 0, 255]
    };
    let (mut sse, mut bits) = (0u64, 0u64);
    for (i, &v) in vals.iter().enumerate() {
        let (mut k, mut best) = (0usize, i32::from(v).abs_diff(i32::from(pal[0])));
        for (j, &cand) in pal.iter().enumerate().skip(1) {
            let d = i32::from(v).abs_diff(i32::from(cand));
            if d < best {
                (best, k) = (d, j);
            }
        }
        sse += u64::from(best) * u64::from(best);
        bits |= (k as u64) << (i * 3);
    }
    let b = bits.to_le_bytes();
    (sse, [a0, a1, b[0], b[1], b[2], b[3], b[4], b[5]])
}

fn encode_bc4_block(vals: &[u8; 16]) -> [u8; 8] {
    let (mut lo, mut hi, mut in_lo, mut in_hi, mut extreme) = (255u8, 0u8, 255u8, 0u8, false);
    for &v in vals {
        (lo, hi) = (lo.min(v), hi.max(v));
        if v == 0 || v == 255 {
            extreme = true;
        } else {
            (in_lo, in_hi) = (in_lo.min(v), in_hi.max(v));
        }
    }
    let mut best = fit_bc4(vals, hi, lo);
    if best.0 > 0 && extreme && in_lo <= in_hi {
        let six = fit_bc4(vals, in_lo, in_hi);
        if six.0 < best.0 {
            best = six;
        }
    }
    best.1
}

fn encode_rows(
    w: u32,
    h: u32,
    bpp: usize,
    actual: usize,
    name: &str,
    block_bytes: usize,
    f: impl Fn(usize, usize, &mut [u8]) + Sync,
) -> Vec<u8> {
    if w == 0 || h == 0 {
        return Vec::new();
    }
    let need = (w as usize)
        .checked_mul(h as usize)
        .and_then(|px| px.checked_mul(bpp))
        .unwrap_or_else(|| panic!("{name}: dimensions {w}x{h} overflow buffer size"));
    assert!(
        actual >= need,
        "{name}: input too short ({actual} < {need} bytes for {w}x{h})"
    );
    let (bw, bh) = (w.div_ceil(4) as usize, h.div_ceil(4) as usize);
    let mut out = vec![0u8; bw * bh * block_bytes];
    out.par_chunks_mut(bw * block_bytes)
        .enumerate()
        .for_each(|(by, row)| {
            for bx in 0..bw {
                f(bx, by, &mut row[bx * block_bytes..(bx + 1) * block_bytes]);
            }
        });
    out
}

/// Encodes an RGBA8 image into deterministic BC1 blocks (8 bytes per 4x4 block).
pub fn encode_bc1_rgba(rgba: &[u8], w: u32, h: u32, punchthrough_alpha: bool) -> Vec<u8> {
    encode_rows(w, h, 4, rgba.len(), "encode_bc1_rgba", 8, |bx, by, dst| {
        let blk = encode_bc1_block(&extract_rgba(rgba, w, h, bx, by), punchthrough_alpha);
        dst.copy_from_slice(&blk);
    })
}

/// Encodes an RGBA8 image into deterministic BC3 blocks (16 bytes per 4x4 block).
pub fn encode_bc3_rgba(rgba: &[u8], w: u32, h: u32) -> Vec<u8> {
    encode_rows(w, h, 4, rgba.len(), "encode_bc3_rgba", 16, |bx, by, dst| {
        dst[..8].copy_from_slice(&encode_bc4_block(&extract_ch(rgba, w, h, bx, by, 4, 3)));
        dst[8..].copy_from_slice(&encode_bc1_block(&extract_rgba(rgba, w, h, bx, by), false));
    })
}

/// Encodes a single-channel R8 image into deterministic BC4 blocks (8 bytes per 4x4 block).
pub fn encode_bc4_r(r: &[u8], w: u32, h: u32) -> Vec<u8> {
    encode_rows(w, h, 1, r.len(), "encode_bc4_r", 8, |bx, by, dst| {
        dst.copy_from_slice(&encode_bc4_block(&extract_ch(r, w, h, bx, by, 1, 0)));
    })
}

/// Encodes a two-channel RG8 image into deterministic BC5 blocks (16 bytes per 4x4 block).
pub fn encode_bc5_rg(rg: &[u8], w: u32, h: u32) -> Vec<u8> {
    encode_rows(w, h, 2, rg.len(), "encode_bc5_rg", 16, |bx, by, dst| {
        dst[..8].copy_from_slice(&encode_bc4_block(&extract_ch(rg, w, h, bx, by, 2, 0)));
        dst[8..].copy_from_slice(&encode_bc4_block(&extract_ch(rg, w, h, bx, by, 2, 1)));
    })
}
