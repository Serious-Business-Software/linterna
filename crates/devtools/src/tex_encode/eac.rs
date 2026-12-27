//! Pure-Rust deterministic EAC 8-bit alpha, R11, and RG11 block encoders.

use rayon::prelude::{IndexedParallelIterator, ParallelIterator, ParallelSliceMut};

const EAC_MOD: [[i32; 8]; 16] = [
    [-3, -6, -9, -15, 2, 5, 8, 14],
    [-3, -7, -10, -13, 2, 6, 9, 12],
    [-2, -5, -8, -13, 1, 4, 7, 12],
    [-2, -4, -6, -13, 1, 3, 5, 12],
    [-3, -6, -8, -12, 2, 5, 7, 11],
    [-3, -7, -9, -11, 2, 6, 8, 10],
    [-4, -7, -8, -11, 3, 6, 7, 10],
    [-3, -5, -8, -11, 2, 4, 7, 10],
    [-2, -6, -8, -10, 1, 5, 7, 9],
    [-2, -5, -8, -10, 1, 4, 7, 9],
    [-2, -4, -8, -10, 1, 3, 7, 9],
    [-2, -5, -7, -10, 1, 4, 6, 9],
    [-3, -4, -7, -10, 2, 3, 6, 9],
    [-1, -2, -3, -10, 0, 1, 2, 9],
    [-4, -6, -8, -9, 3, 5, 7, 8],
    [-3, -5, -7, -9, 2, 4, 6, 8],
];

fn clamped_idx(w: u32, h: u32, bx: usize, by: usize, dx: usize, dy: usize) -> usize {
    (by * 4 + dy).min(h as usize - 1) * w as usize + (bx * 4 + dx).min(w as usize - 1)
}

/// Extracts a 4x4 RGBA block in ETC2/EAC column-major order (`i = x * 4 + y`).
pub(super) fn extract_rgba(src: &[u8], w: u32, h: u32, bx: usize, by: usize) -> [[u8; 4]; 16] {
    core::array::from_fn(|i| {
        let off = clamped_idx(w, h, bx, by, i / 4, i % 4) * 4;
        [src[off], src[off + 1], src[off + 2], src[off + 3]]
    })
}

/// Extracts a single channel 4x4 block in ETC2/EAC column-major order (`i = x * 4 + y`).
pub(super) fn extract_ch(
    src: &[u8],
    w: u32,
    h: u32,
    bx: usize,
    by: usize,
    stride: usize,
    ch: usize,
) -> [u8; 16] {
    core::array::from_fn(|i| src[clamped_idx(w, h, bx, by, i / 4, i % 4) * stride + ch])
}

/// Encodes 4x4 blocks row-by-row with deterministic disjoint output slices.
pub(super) fn encode_blocks(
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

fn eval_eac(
    vals: &[i32; 16],
    base: i32,
    mult: i32,
    tbl: usize,
    is_r11: bool,
) -> (u64, i64, [u8; 16]) {
    let max_v = if is_r11 { 2047 } else { 255 };
    let eff = if is_r11 {
        if mult == 0 { 1 } else { mult * 8 }
    } else {
        mult
    };
    let anchor = if is_r11 { base * 8 + 4 } else { base };
    let mods = EAC_MOD[tbl];
    let pal = mods.map(|m| (anchor + m * eff).clamp(0, max_v));
    let (mut sse, mut res, mut idx) = (0u64, 0i64, [0u8; 16]);
    for (i, &v) in vals.iter().enumerate() {
        let (mut k, mut best) = (0usize, (v - pal[0]).abs());
        for (j, &p) in pal.iter().enumerate().skip(1) {
            let d = (v - p).abs();
            if d < best {
                (best, k) = (d, j);
            }
        }
        sse += (i64::from(best) * i64::from(best)) as u64;
        res += i64::from(v - pal[k]);
        idx[i] = k as u8;
    }
    (sse, res, idx)
}

fn pack_eac(base: i32, mult: i32, tbl: usize, idx: &[u8; 16]) -> [u8; 8] {
    let mut word = (u64::from(base as u8) << 56)
        | (u64::from(mult as u8) << 52)
        | (u64::from(tbl as u8) << 48);
    for (i, &k) in idx.iter().enumerate() {
        word |= u64::from(k) << (45 - 3 * i);
    }
    word.to_be_bytes()
}

fn encode_eac_block(vals: &[i32; 16], is_r11: bool) -> [u8; 8] {
    let (lo, hi) = vals
        .iter()
        .fold((i32::MAX, i32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    if lo == hi {
        if !is_r11 {
            return pack_eac(lo, 0, 0, &[0; 16]);
        }
        let b = ((lo - 4).max(0) / 8).clamp(0, 255);
        let mut best = (u64::MAX, b, [4u8; 16]);
        for bc in [(b - 1).max(0), b, (b + 1).min(255)] {
            let (sse, _, idx) = eval_eac(vals, bc, 0, 13, true);
            if sse < best.0 {
                best = (sse, bc, idx);
            }
        }
        return pack_eac(best.1, 0, 13, &best.2);
    }

    let scale = if is_r11 { 8 } else { 1 };
    let (mut best_sse, mut best_cfg) = (u64::MAX, (0i32, 1i32, 0usize, [0u8; 16]));
    let try_zero = is_r11 && hi - lo <= 24;
    for (tbl, mods) in EAC_MOD.iter().enumerate() {
        let (m_min, m_max) = (mods[3], mods[7]);
        let span = (m_max - m_min) * scale;
        let est = ((hi - lo) + span / 2) / span;
        let m_cands = [
            if try_zero { 0 } else { (est - 1).clamp(1, 15) },
            est.clamp(1, 15),
            (est + 1).clamp(1, 15),
        ];
        for (mi, &mult) in m_cands.iter().enumerate() {
            if mi > 0 && m_cands[..mi].contains(&mult) {
                continue;
            }
            let eff = if is_r11 {
                if mult == 0 { 1 } else { mult * 8 }
            } else {
                mult
            };
            let center = (lo + hi) - (m_min + m_max) * eff;
            let b0 = if is_r11 {
                (center / 2 - 4) / 8
            } else {
                center / 2
            }
            .clamp(0, 255);
            let (sse, res, idx) = eval_eac(vals, b0, mult, tbl, is_r11);
            if sse < best_sse {
                best_sse = sse;
                best_cfg = (b0, mult, tbl, idx);
            }
            if best_sse == 0 {
                return pack_eac(best_cfg.0, best_cfg.1, best_cfg.2, &best_cfg.3);
            }
            let shift = if is_r11 { (res / 16) / 8 } else { res / 16 } as i32;
            let b1 = (b0 + shift).clamp(0, 255);
            if b1 != b0 {
                let (s1, _, i1) = eval_eac(vals, b1, mult, tbl, is_r11);
                if s1 < best_sse {
                    best_sse = s1;
                    best_cfg = (b1, mult, tbl, i1);
                }
            }
        }
    }
    pack_eac(best_cfg.0, best_cfg.1, best_cfg.2, &best_cfg.3)
}

/// Encodes an 8-bit alpha block in column-major order for `ETC2 RGBA8`.
pub(super) fn encode_alpha8_block(alpha: &[u8; 16]) -> [u8; 8] {
    encode_eac_block(&alpha.map(i32::from), false)
}

fn encode_r11_block(vals: &[u8; 16]) -> [u8; 8] {
    let u11 = vals.map(|v| (i32::from(v) * 2047 + 127) / 255);
    encode_eac_block(&u11, true)
}

/// Encodes a single-channel R8 image into deterministic EAC R11 blocks (8 bytes per 4x4 block).
pub fn encode_eac_r11(r: &[u8], w: u32, h: u32) -> Vec<u8> {
    encode_blocks(w, h, 1, r.len(), "encode_eac_r11", 8, |bx, by, dst| {
        dst.copy_from_slice(&encode_r11_block(&extract_ch(r, w, h, bx, by, 1, 0)));
    })
}

/// Encodes a two-channel RG8 image into deterministic EAC RG11 blocks (16 bytes per 4x4 block).
pub fn encode_eac_rg11(rg: &[u8], w: u32, h: u32) -> Vec<u8> {
    encode_blocks(w, h, 2, rg.len(), "encode_eac_rg11", 16, |bx, by, dst| {
        dst[..8].copy_from_slice(&encode_r11_block(&extract_ch(rg, w, h, bx, by, 2, 0)));
        dst[8..].copy_from_slice(&encode_r11_block(&extract_ch(rg, w, h, bx, by, 2, 1)));
    })
}
