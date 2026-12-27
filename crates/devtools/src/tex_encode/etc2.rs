//! Pure-Rust deterministic ETC2 RGB8, RGB8A1, and RGBA8 block encoders.

use super::eac::{encode_alpha8_block, encode_blocks, extract_rgba};

const RGB_MOD: [[i32; 2]; 8] = [
    [2, 8],
    [5, 17],
    [9, 29],
    [13, 42],
    [18, 60],
    [24, 80],
    [33, 106],
    [47, 183],
];
const SPLIT_VERT: [[usize; 8]; 2] = [[0, 1, 2, 3, 4, 5, 6, 7], [8, 9, 10, 11, 12, 13, 14, 15]];
const SPLIT_HORZ: [[usize; 8]; 2] = [[0, 1, 4, 5, 8, 9, 12, 13], [2, 3, 6, 7, 10, 11, 14, 15]];

fn qbits(v: i32, max: i32) -> i32 {
    ((v.clamp(0, 255) * max + 127) / 255).clamp(0, max)
}
fn ext(c: i32, bits: u32) -> i32 {
    (c << (8 - bits)) | (c >> (2 * bits - 8))
}

fn rgb_sq(p: [u8; 4], c: [i32; 3]) -> u64 {
    let mut sum = 0u64;
    for ch in 0..3 {
        let d = i32::from(p[ch]) - c[ch];
        sum += (d * d) as u64;
    }
    sum
}

fn subblock_mean(px: &[[u8; 4]; 16], idxs: &[usize; 8], skip_transp: bool) -> Option<[i32; 3]> {
    let (mut sum, mut n) = ([0i32; 3], 0i32);
    for &i in idxs {
        if skip_transp && px[i][3] < 128 {
            continue;
        }
        for (ch, s) in sum.iter_mut().enumerate() {
            *s += i32::from(px[i][ch]);
        }
        n += 1;
    }
    (n > 0).then(|| sum.map(|s| (s + n / 2) / n))
}

fn fit_subblock(
    px: &[[u8; 4]; 16],
    idxs: &[usize; 8],
    base: [i32; 3],
    punch_transp: bool,
) -> (u64, u8, u16, u16) {
    let mut best = (u64::MAX, 0u8, 0u16, 0u16);
    for (cw, &[t0, t1]) in RGB_MOD.iter().enumerate() {
        let mods = if punch_transp {
            [0, t1, 0, -t1]
        } else {
            [t0, t1, -t0, -t1]
        };
        let pal = mods.map(|m| base.map(|v| (v + m).clamp(0, 255)));
        let (mut sse, mut msb, mut lsb) = (0u64, 0u16, 0u16);
        for &i in idxs {
            let k = if punch_transp && px[i][3] < 128 {
                2usize
            } else {
                let choices: &[usize] = if punch_transp {
                    &[0, 1, 3]
                } else {
                    &[0, 1, 2, 3]
                };
                let (mut bk, mut bd) = (choices[0], rgb_sq(px[i], pal[choices[0]]));
                for &c in &choices[1..] {
                    let d = rgb_sq(px[i], pal[c]);
                    if d < bd {
                        (bd, bk) = (d, c);
                    }
                }
                sse += bd;
                bk
            };
            msb |= ((k >> 1) as u16) << i;
            lsb |= ((k & 1) as u16) << i;
        }
        if sse < best.0 {
            best = (sse, cw as u8, msb, lsb);
        }
    }
    best
}

fn try_planar(px: &[[u8; 4]; 16]) -> (u64, [u8; 8]) {
    let (mut o, mut h, mut v) = ([0i32; 3], [0i32; 3], [0i32; 3]);
    let maxs = [63, 127, 63];
    for ch in 0..3 {
        let (mut sum, mut sx, mut sy) = (0.0f32, 0.0f32, 0.0f32);
        for (i, p) in px.iter().enumerate() {
            let val = f32::from(p[ch]);
            sum += val;
            sx += ((i / 4) as f32 - 1.5) * val;
            sy += ((i % 4) as f32 - 1.5) * val;
        }
        let (b, c) = (sx / 20.0, sy / 20.0);
        let a = sum / 16.0 - 1.5 * b - 1.5 * c;
        o[ch] = qbits((a + 0.5) as i32, maxs[ch]);
        h[ch] = qbits((a + 4.0 * b + 0.5) as i32, maxs[ch]);
        v[ch] = qbits((a + 4.0 * c + 0.5) as i32, maxs[ch]);
    }
    let (o8, h8, v8) = (
        [ext(o[0], 6), ext(o[1], 7), ext(o[2], 6)],
        [ext(h[0], 6), ext(h[1], 7), ext(h[2], 6)],
        [ext(v[0], 6), ext(v[1], 7), ext(v[2], 6)],
    );
    let mut sse = 0u64;
    for (i, &p) in px.iter().enumerate() {
        let (x, y) = ((i / 4) as i32, (i % 4) as i32);
        let rgb = [0, 1, 2].map(|ch| {
            ((x * (h8[ch] - o8[ch]) + y * (v8[ch] - o8[ch]) + 4 * o8[ch] + 2) >> 2).clamp(0, 255)
        });
        sse += rgb_sq(p, rgb);
    }
    let (o, h, v) = (
        o.map(|x| x as u64),
        h.map(|x| x as u64),
        v.map(|x| x as u64),
    );
    let mut b0 = ((o[0] & 0x3F) << 1) | ((o[1] >> 6) & 1);
    b0 |= ((b0 >> 2) & 1) << 7;
    let mut b1 = ((o[1] & 0x3F) << 1) | ((o[2] >> 5) & 1);
    b1 |= ((b1 >> 2) & 1) << 7;
    let (bo43, bo21, bo0) = ((o[2] >> 3) & 3, (o[2] >> 1) & 3, o[2] & 1);
    let b2_neg = (bo43 << 3) | 4 | bo21;
    let b2 = if (b2_neg >> 3) as i32 + ((b2_neg & 7) as i32 - 8) < 0 {
        b2_neg
    } else {
        0xE0 | (bo43 << 3) | bo21
    };
    let b3 = (bo0 << 7) | (((h[0] >> 1) & 0x1F) << 2) | 2 | (h[0] & 1);
    let word = (b0 << 56)
        | (b1 << 48)
        | (b2 << 40)
        | (b3 << 32)
        | (h[1] << 25)
        | (h[2] << 19)
        | (v[0] << 13)
        | (v[1] << 6)
        | v[2];
    (sse, word.to_be_bytes())
}

fn pack_split(b: [u8; 3], cw: [u8; 2], bit33: bool, flip: bool, msb: u16, lsb: u16) -> [u8; 8] {
    let b3 = (cw[0] << 5) | (cw[1] << 2) | (u8::from(bit33) << 1) | u8::from(flip);
    let ([m0, m1], [l0, l1]) = (msb.to_be_bytes(), lsb.to_be_bytes());
    [b[0], b[1], b[2], b3, m0, m1, l0, l1]
}

fn try_diff(
    px: &[[u8; 4]; 16],
    split: &[[usize; 8]; 2],
    flip: bool,
    c0: [i32; 3],
    c1: [i32; 3],
    bit33: bool,
    punch_transp: bool,
) -> (u64, [u8; 8]) {
    let (s0, cw0, m0, l0) = fit_subblock(px, &split[0], c0.map(|v| ext(v, 5)), punch_transp);
    let (s1, cw1, m1, l1) = fit_subblock(px, &split[1], c1.map(|v| ext(v, 5)), punch_transp);
    let d = [0, 1, 2].map(|ch| ((c1[ch] - c0[ch]) & 7) as u8);
    let b = [0, 1, 2].map(|ch| ((c0[ch] as u8) << 3) | d[ch]);
    (
        s0 + s1,
        pack_split(b, [cw0, cw1], bit33, flip, m0 | m1, l0 | l1),
    )
}

fn try_indiv(
    px: &[[u8; 4]; 16],
    split: &[[usize; 8]; 2],
    flip: bool,
    m0: [i32; 3],
    m1: [i32; 3],
) -> (u64, [u8; 8]) {
    let (c0, c1) = (m0.map(|v| qbits(v, 15)), m1.map(|v| qbits(v, 15)));
    let (s0, cw0, ms0, ls0) = fit_subblock(px, &split[0], c0.map(|v| ext(v, 4)), false);
    let (s1, cw1, ms1, ls1) = fit_subblock(px, &split[1], c1.map(|v| ext(v, 4)), false);
    let b = [0, 1, 2].map(|ch| ((c0[ch] as u8) << 4) | (c1[ch] as u8));
    (
        s0 + s1,
        pack_split(b, [cw0, cw1], false, flip, ms0 | ms1, ls0 | ls1),
    )
}

fn encode_rgb_block(px: &[[u8; 4]; 16], punch: bool) -> [u8; 8] {
    let has_transp = punch && px.iter().any(|p| p[3] < 128);
    let mut best = (u64::MAX, [0u8; 8]);
    let mut take = |cand: (u64, [u8; 8])| {
        if cand.0 < best.0 {
            best = cand;
        }
    };
    if !has_transp {
        take(try_planar(px));
    }
    for (flip, split) in [(false, &SPLIT_VERT), (true, &SPLIT_HORZ)] {
        let m0 = subblock_mean(px, &split[0], has_transp);
        let m1 = subblock_mean(px, &split[1], has_transp);
        let (avg0, avg1) = match (m0, m1) {
            (None, None) => return pack_split([0; 3], [0; 2], false, false, 0xFFFF, 0),
            (Some(a), None) => (a, a),
            (None, Some(b)) => (b, b),
            (Some(a), Some(b)) => (a, b),
        };
        let (q0, q1) = (avg0.map(|v| qbits(v, 31)), avg1.map(|v| qbits(v, 31)));
        let c1_from_0 = [0, 1, 2].map(|ch| q1[ch].clamp((q0[ch] - 4).max(0), (q0[ch] + 3).min(31)));
        take(try_diff(
            px,
            split,
            flip,
            q0,
            c1_from_0,
            !has_transp,
            has_transp,
        ));
        let in_range = (0..3).all(|ch| (-4..=3).contains(&(q1[ch] - q0[ch])));
        if !in_range {
            let c0_from_1 =
                [0, 1, 2].map(|ch| q0[ch].clamp((q1[ch] - 3).max(0), (q1[ch] + 4).min(31)));
            take(try_diff(
                px,
                split,
                flip,
                c0_from_1,
                q1,
                !has_transp,
                has_transp,
            ));
        }
        if !punch {
            take(try_indiv(px, split, flip, avg0, avg1));
        }
    }
    best.1
}

/// Encodes an RGBA8 image into deterministic ETC2 RGB8 blocks (8 bytes per 4x4 block).
pub fn encode_etc2_rgb8(rgba: &[u8], w: u32, h: u32) -> Vec<u8> {
    encode_blocks(w, h, 4, rgba.len(), "encode_etc2_rgb8", 8, |bx, by, dst| {
        dst.copy_from_slice(&encode_rgb_block(&extract_rgba(rgba, w, h, bx, by), false));
    })
}

/// Encodes an RGBA8 image into deterministic ETC2 RGB8A1 punchthrough blocks (8 bytes per 4x4 block).
pub fn encode_etc2_rgb8a1(rgba: &[u8], w: u32, h: u32) -> Vec<u8> {
    encode_blocks(
        w,
        h,
        4,
        rgba.len(),
        "encode_etc2_rgb8a1",
        8,
        |bx, by, dst| {
            dst.copy_from_slice(&encode_rgb_block(&extract_rgba(rgba, w, h, bx, by), true));
        },
    )
}

/// Encodes an RGBA8 image into deterministic ETC2 RGBA8 blocks (16 bytes per 4x4 block).
pub fn encode_etc2_rgba8(rgba: &[u8], w: u32, h: u32) -> Vec<u8> {
    encode_blocks(
        w,
        h,
        4,
        rgba.len(),
        "encode_etc2_rgba8",
        16,
        |bx, by, dst| {
            let px = extract_rgba(rgba, w, h, bx, by);
            let alpha = px.map(|p| p[3]);
            dst[..8].copy_from_slice(&encode_alpha8_block(&alpha));
            dst[8..].copy_from_slice(&encode_rgb_block(&px, false));
        },
    )
}
