//! Pure-Rust BC1, BC3, BC4, and BC5 block decoders (little-endian, row-major).

use super::scatter;

fn rgb565_to_rgb8(c: u16) -> [u8; 3] {
    let [r, g, b] = [
        ((c >> 11) & 31) as u8,
        ((c >> 5) & 63) as u8,
        (c & 31) as u8,
    ];
    [
        (r << 3) | (r >> 2),
        (g << 2) | (g >> 4),
        (b << 3) | (b >> 2),
    ]
}

fn bc1_block(blk: &[u8], allow_punch: bool) -> [[u8; 4]; 16] {
    let c0 = u16::from_le_bytes([blk[0], blk[1]]);
    let c1 = u16::from_le_bytes([blk[2], blk[3]]);
    let bits = u32::from_le_bytes([blk[4], blk[5], blk[6], blk[7]]);
    let (p0, p1) = (rgb565_to_rgb8(c0), rgb565_to_rgb8(c1));
    let rgba = |c: [u8; 3]| [c[0], c[1], c[2], 255];
    let pal = if c0 > c1 || !allow_punch {
        let p2 = [0, 1, 2].map(|c| ((2 * u16::from(p0[c]) + u16::from(p1[c]) + 1) / 3) as u8);
        let p3 = [0, 1, 2].map(|c| ((u16::from(p0[c]) + 2 * u16::from(p1[c]) + 1) / 3) as u8);
        [rgba(p0), rgba(p1), rgba(p2), rgba(p3)]
    } else {
        let p2 = [0, 1, 2].map(|c| ((u16::from(p0[c]) + u16::from(p1[c])) / 2) as u8);
        [rgba(p0), rgba(p1), rgba(p2), [0, 0, 0, 0]]
    };
    core::array::from_fn(|i| pal[((bits >> (i * 2)) & 3) as usize])
}

fn bc4_block(blk: &[u8]) -> [u8; 16] {
    let (a0, a1) = (u16::from(blk[0]), u16::from(blk[1]));
    let bits = (0..6).fold(0u64, |acc, i| acc | (u64::from(blk[2 + i]) << (i * 8)));
    let pal = if a0 > a1 {
        let l = |k: u16| (((7 - k) * a0 + k * a1 + 3) / 7) as u8;
        [a0 as u8, a1 as u8, l(1), l(2), l(3), l(4), l(5), l(6)]
    } else {
        let l = |k: u16| (((5 - k) * a0 + k * a1 + 2) / 5) as u8;
        [a0 as u8, a1 as u8, l(1), l(2), l(3), l(4), 0, 255]
    };
    core::array::from_fn(|i| pal[((bits >> (i * 3)) & 7) as usize])
}

pub(super) fn decode_bc1(d: &[u8], w: u32, h: u32) -> Vec<u8> {
    scatter(d, w, h, 8, false, |b| bc1_block(b, true))
}

pub(super) fn decode_bc3(d: &[u8], w: u32, h: u32) -> Vec<u8> {
    scatter(d, w, h, 16, false, |b| {
        let (a, rgb) = (bc4_block(&b[..8]), bc1_block(&b[8..], false));
        core::array::from_fn(|i| [rgb[i][0], rgb[i][1], rgb[i][2], a[i]])
    })
}

pub(super) fn decode_bc4(d: &[u8], w: u32, h: u32) -> Vec<u8> {
    scatter(d, w, h, 8, false, |b| bc4_block(b).map(|v| [v]))
}

pub(super) fn decode_bc5(d: &[u8], w: u32, h: u32) -> Vec<u8> {
    scatter(d, w, h, 16, false, |b| {
        let (r, g) = (bc4_block(&b[..8]), bc4_block(&b[8..]));
        core::array::from_fn(|i| [r[i], g[i]])
    })
}
