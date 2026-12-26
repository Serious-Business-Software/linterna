//! Pure-Rust ETC2 RGB8/RGB8A1/RGBA8 and EAC R11/RG11 decoders (big-endian, column-major).

use super::scatter;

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
const DIST_TBL: [i32; 8] = [3, 6, 11, 16, 23, 32, 41, 64];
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

fn cl8(v: i32) -> u8 {
    v.clamp(0, 255) as u8
}
fn ext(v: u64, bits: u32) -> i32 {
    ((v << (8 - bits)) | (v >> (2 * bits - 8))) as i32
}
fn s3(v: u8) -> i32 {
    let x = i32::from(v & 7);
    if x >= 4 { x - 8 } else { x }
}
fn idx_at(msb: u16, lsb: u16, i: usize) -> usize {
    ((((msb >> i) & 1) << 1) | ((lsb >> i) & 1)) as usize
}

fn paint_pal(pal: [[i32; 3]; 4], b: &[u8], opaque: bool) -> [[u8; 4]; 16] {
    let (msb, lsb) = (
        u16::from_be_bytes([b[4], b[5]]),
        u16::from_be_bytes([b[6], b[7]]),
    );
    core::array::from_fn(|i| {
        let k = idx_at(msb, lsb, i);
        if !opaque && k == 2 {
            [0; 4]
        } else {
            [cl8(pal[k][0]), cl8(pal[k][1]), cl8(pal[k][2]), 255]
        }
    })
}

fn decode_t(b: &[u8], opaque: bool) -> [[u8; 4]; 16] {
    let r1 = ext(u64::from(((b[0] >> 3) & 3) << 2 | (b[0] & 3)), 4);
    let (g1, b1) = (ext(u64::from(b[1] >> 4), 4), ext(u64::from(b[1] & 15), 4));
    let (r2, g2, b2) = (
        ext(u64::from(b[2] >> 4), 4),
        ext(u64::from(b[2] & 15), 4),
        ext(u64::from(b[3] >> 4), 4),
    );
    let d = DIST_TBL[(((b[3] >> 2) & 3) << 1 | (b[3] & 1)) as usize];
    paint_pal(
        [
            [r1, g1, b1],
            [r2 + d, g2 + d, b2 + d],
            [r2, g2, b2],
            [r2 - d, g2 - d, b2 - d],
        ],
        b,
        opaque,
    )
}

fn decode_h(b: &[u8], opaque: bool) -> [[u8; 4]; 16] {
    let r1 = ext(u64::from((b[0] >> 3) & 15), 4);
    let g1 = ext(u64::from(((b[0] & 7) << 1) | ((b[1] >> 4) & 1)), 4);
    let b1 = ext(
        u64::from(((b[1] >> 3) & 1) << 3 | ((b[1] & 3) << 1) | ((b[2] >> 7) & 1)),
        4,
    );
    let r2 = ext(u64::from((b[2] >> 3) & 15), 4);
    let g2 = ext(u64::from(((b[2] & 7) << 1) | ((b[3] >> 7) & 1)), 4);
    let b2 = ext(u64::from((b[3] >> 3) & 15), 4);
    let c1_ge = ((r1 << 16) | (g1 << 8) | b1) >= ((r2 << 16) | (g2 << 8) | b2);
    let d = DIST_TBL[(((b[3] >> 2) & 1) << 2 | (b[3] & 1) << 1 | u8::from(c1_ge)) as usize];
    paint_pal(
        [
            [r1 + d, g1 + d, b1 + d],
            [r1 - d, g1 - d, b1 - d],
            [r2 + d, g2 + d, b2 + d],
            [r2 - d, g2 - d, b2 - d],
        ],
        b,
        opaque,
    )
}

fn decode_planar(v: u64) -> [[u8; 4]; 16] {
    let (ro, go) = (
        ext((v >> 57) & 63, 6),
        ext((((v >> 56) & 1) << 6) | ((v >> 49) & 63), 7),
    );
    let bo = ext(
        (((v >> 48) & 1) << 5) | (((v >> 43) & 3) << 3) | ((v >> 39) & 7),
        6,
    );
    let (rh, gh, bh) = (
        ext((((v >> 34) & 31) << 1) | ((v >> 32) & 1), 6),
        ext((v >> 25) & 127, 7),
        ext((v >> 19) & 63, 6),
    );
    let (rv, gv, bv) = (
        ext((v >> 13) & 63, 6),
        ext((v >> 6) & 127, 7),
        ext(v & 63, 6),
    );
    core::array::from_fn(|i| {
        let (x, y) = ((i / 4) as i32, (i % 4) as i32);
        let ch = |o, h, vt| cl8((x * (h - o) + y * (vt - o) + 4 * o + 2) >> 2);
        [ch(ro, rh, rv), ch(go, gh, gv), ch(bo, bh, bv), 255]
    })
}

fn decode_etc2_rgb_block(b: &[u8], punch: bool) -> [[u8; 4]; 16] {
    let (b0, b1, b2, b3) = (b[0], b[1], b[2], b[3]);
    let (flag33, flip) = ((b3 >> 1) & 1 == 1, b3 & 1 == 1);
    let (is_diff, is_opaque) = (punch || flag33, !punch || flag33);
    if is_diff {
        let (r, dr) = ((b0 >> 3) as i32, s3(b0));
        let (g, dg) = ((b1 >> 3) as i32, s3(b1));
        let (bl, db) = ((b2 >> 3) as i32, s3(b2));
        if !(0..=31).contains(&(r + dr)) {
            return decode_t(b, is_opaque);
        }
        if !(0..=31).contains(&(g + dg)) {
            return decode_h(b, is_opaque);
        }
        if !(0..=31).contains(&(bl + db)) {
            return decode_planar(u64::from_be_bytes(b[..8].try_into().expect("8B")));
        }
        let base = [
            [ext(r as u64, 5), ext(g as u64, 5), ext(bl as u64, 5)],
            [
                ext((r + dr) as u64, 5),
                ext((g + dg) as u64, 5),
                ext((bl + db) as u64, 5),
            ],
        ];
        return decode_split(base, b, flip, is_opaque);
    }
    let base = [
        [
            ext(u64::from(b0 >> 4), 4),
            ext(u64::from(b1 >> 4), 4),
            ext(u64::from(b2 >> 4), 4),
        ],
        [
            ext(u64::from(b0 & 15), 4),
            ext(u64::from(b1 & 15), 4),
            ext(u64::from(b2 & 15), 4),
        ],
    ];
    decode_split(base, b, flip, true)
}

fn decode_split(base: [[i32; 3]; 2], b: &[u8], flip: bool, opaque: bool) -> [[u8; 4]; 16] {
    let cw = [(b[3] >> 5) as usize, ((b[3] >> 2) & 7) as usize];
    let (msb, lsb) = (
        u16::from_be_bytes([b[4], b[5]]),
        u16::from_be_bytes([b[6], b[7]]),
    );
    core::array::from_fn(|i| {
        let sb = usize::from(if flip { (i % 4) >= 2 } else { (i / 4) >= 2 });
        let k = idx_at(msb, lsb, i);
        if !opaque && k == 2 {
            return [0; 4];
        }
        let [t0, t1] = RGB_MOD[cw[sb]];
        let d = if !opaque {
            [0, t1, 0, -t1][k]
        } else {
            [t0, t1, -t0, -t1][k]
        };
        [
            cl8(base[sb][0] + d),
            cl8(base[sb][1] + d),
            cl8(base[sb][2] + d),
            255,
        ]
    })
}

fn decode_eac_u8(b: &[u8], r11: bool) -> [u8; 16] {
    let v = u64::from_be_bytes(b[..8].try_into().expect("8B"));
    let (base, mult, tbl) = (
        ((v >> 56) & 255) as i32,
        ((v >> 52) & 15) as i32,
        ((v >> 48) & 15) as usize,
    );
    core::array::from_fn(|i| {
        let m = EAC_MOD[tbl][((v >> (45 - 3 * i)) & 7) as usize];
        if r11 {
            let s = base * 8 + 4 + m * if mult == 0 { 1 } else { mult * 8 };
            ((s.clamp(0, 2047) * 255 + 1023) / 2047) as u8
        } else {
            cl8(base + m * mult)
        }
    })
}

pub(super) fn decode_etc2_rgb8(d: &[u8], w: u32, h: u32) -> Vec<u8> {
    scatter(d, w, h, 8, true, |b| decode_etc2_rgb_block(b, false))
}
pub(super) fn decode_etc2_rgb8a1(d: &[u8], w: u32, h: u32) -> Vec<u8> {
    scatter(d, w, h, 8, true, |b| decode_etc2_rgb_block(b, true))
}
pub(super) fn decode_etc2_rgba8(d: &[u8], w: u32, h: u32) -> Vec<u8> {
    scatter(d, w, h, 16, true, |b| {
        let (a, rgb) = (
            decode_eac_u8(&b[..8], false),
            decode_etc2_rgb_block(&b[8..], false),
        );
        core::array::from_fn(|i| [rgb[i][0], rgb[i][1], rgb[i][2], a[i]])
    })
}
pub(super) fn decode_eac_r11(d: &[u8], w: u32, h: u32) -> Vec<u8> {
    scatter(d, w, h, 8, true, |b| decode_eac_u8(b, true).map(|v| [v]))
}
pub(super) fn decode_eac_rg11(d: &[u8], w: u32, h: u32) -> Vec<u8> {
    scatter(d, w, h, 16, true, |b| {
        let (r, g) = (decode_eac_u8(&b[..8], true), decode_eac_u8(&b[8..], true));
        core::array::from_fn(|i| [r[i], g[i]])
    })
}
