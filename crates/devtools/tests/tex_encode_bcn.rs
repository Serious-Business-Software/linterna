use devtools::tex_encode::{
    EncodeQuality, encode_bc1_rgba, encode_bc3_rgba, encode_bc4_r, encode_bc5_rg,
};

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

fn decode_bc1_block(blk: &[u8]) -> [[u8; 4]; 16] {
    let c0 = u16::from_le_bytes([blk[0], blk[1]]);
    let c1 = u16::from_le_bytes([blk[2], blk[3]]);
    let bits = u32::from_le_bytes([blk[4], blk[5], blk[6], blk[7]]);
    let (p0, p1) = (rgb565_to_rgb8(c0), rgb565_to_rgb8(c1));
    let rgba = |c: [u8; 3]| [c[0], c[1], c[2], 255];
    let pal = if c0 > c1 {
        let p2 = [0, 1, 2].map(|c| ((2 * u16::from(p0[c]) + u16::from(p1[c]) + 1) / 3) as u8);
        let p3 = [0, 1, 2].map(|c| ((u16::from(p0[c]) + 2 * u16::from(p1[c]) + 1) / 3) as u8);
        [rgba(p0), rgba(p1), rgba(p2), rgba(p3)]
    } else {
        let p2 = [0, 1, 2].map(|c| ((u16::from(p0[c]) + u16::from(p1[c])) / 2) as u8);
        [rgba(p0), rgba(p1), rgba(p2), [0, 0, 0, 0]]
    };
    core::array::from_fn(|i| pal[((bits >> (i * 2)) & 3) as usize])
}

fn decode_bc4_block(blk: &[u8]) -> [u8; 16] {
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

fn decode_tiles<const N: usize>(
    data: &[u8],
    w: u32,
    h: u32,
    bsz: usize,
    f: impl Fn(&[u8]) -> [[u8; N]; 16],
) -> Vec<u8> {
    let (bw, bh) = (w.div_ceil(4) as usize, h.div_ceil(4) as usize);
    let (ws, hs) = (w as usize, h as usize);
    let mut out = vec![0u8; ws * hs * N];
    for by in 0..bh {
        for bx in 0..bw {
            for (i, px) in f(&data[(by * bw + bx) * bsz..][..bsz]).iter().enumerate() {
                let (x, y) = (bx * 4 + i % 4, by * 4 + i / 4);
                if x < ws && y < hs {
                    let dst = (y * ws + x) * N;
                    out[dst..dst + N].copy_from_slice(px);
                }
            }
        }
    }
    out
}

fn dec_bc1(d: &[u8], w: u32, h: u32) -> Vec<u8> {
    decode_tiles(d, w, h, 8, decode_bc1_block)
}
fn dec_bc3(d: &[u8], w: u32, h: u32) -> Vec<u8> {
    decode_tiles(d, w, h, 16, |b| {
        let (a, rgb) = (decode_bc4_block(&b[..8]), decode_bc1_block(&b[8..]));
        core::array::from_fn(|i| [rgb[i][0], rgb[i][1], rgb[i][2], a[i]])
    })
}
fn dec_bc4(d: &[u8], w: u32, h: u32) -> Vec<u8> {
    decode_tiles(d, w, h, 8, |b| decode_bc4_block(b).map(|v| [v]))
}
fn dec_bc5(d: &[u8], w: u32, h: u32) -> Vec<u8> {
    decode_tiles(d, w, h, 16, |b| {
        let (r, g) = (decode_bc4_block(&b[..8]), decode_bc4_block(&b[8..]));
        core::array::from_fn(|i| [r[i], g[i]])
    })
}

fn psnr(src: &[u8], dst: &[u8]) -> f64 {
    assert_eq!(src.len(), dst.len());
    let sse: f64 = src
        .iter()
        .zip(dst)
        .map(|(&a, &b)| (f64::from(a) - f64::from(b)).powi(2))
        .sum();
    if sse == 0.0 {
        f64::INFINITY
    } else {
        10.0 * (65025.0 / (sse / src.len() as f64)).log10()
    }
}

fn img<const N: usize>(w: u32, h: u32, f: impl Fn(u32, u32, f32, f32) -> [u8; N]) -> Vec<u8> {
    let mut out = Vec::with_capacity((w * h) as usize * N);
    for y in 0..h {
        for x in 0..w {
            out.extend_from_slice(&f(x, y, x as f32 / w as f32, y as f32 / h as f32));
        }
    }
    out
}

fn b8(f: f32) -> u8 {
    f.clamp(0.0, 255.0) as u8
}

fn albedo_fx(w: u32, h: u32) -> Vec<u8> {
    img(w, h, |x, y, u, v| {
        let g = (u * 18.0 + (v * 9.0).sin() * 1.4).sin() * 14.0;
        let p = if ((x / 16) + (y / 16)).is_multiple_of(2) {
            22.0
        } else {
            -18.0
        };
        [
            b8(135.0 + 70.0 * u + g + p),
            b8(108.0 + 60.0 * v + g * 0.8 + p * 0.6),
            b8(82.0 + 48.0 * (1.0 - u) + 32.0 * v + p * 0.4),
            255,
        ]
    })
}

fn cutout_fx(w: u32, h: u32) -> Vec<u8> {
    img(w, h, |x, y, u, v| {
        let (dx, dy) = (x as f32 - w as f32 * 0.5, y as f32 - h as f32 * 0.5);
        if (dx * dx + dy * dy).sqrt() <= 20.0 + 6.0 * (dx.atan2(dy) * 5.0).sin() {
            [
                b8(60.0 + 70.0 * u),
                b8(110.0 + 95.0 * v),
                b8(40.0 + 50.0 * (1.0 - v)),
                255,
            ]
        } else {
            [0; 4]
        }
    })
}

fn smooth_fx(w: u32, h: u32) -> Vec<u8> {
    img(w, h, |_, _, u, v| {
        let rad = ((u - 0.5).powi(2) + (v - 0.5).powi(2)).sqrt();
        [
            b8(90.0 + 130.0 * u + 20.0 * (v * 12.0).sin()),
            b8(120.0 + 100.0 * v + 18.0 * (u * 10.0).cos()),
            b8(170.0 - 90.0 * u + 50.0 * v),
            b8((1.0 - rad * 2.1) * 290.0),
        ]
    })
}

fn normal_fx(w: u32, h: u32) -> Vec<u8> {
    let t = std::f32::consts::TAU;
    img(w, h, |_, _, u, v| {
        let nx = 0.45 * (u * t * 2.0).cos() * (v * t * 2.0).sin() + 0.12 * (u * t * 5.0).sin();
        let ny = 0.45 * (u * t * 2.0).sin() * (v * t * 2.0).cos() + 0.12 * (v * t * 5.0).cos();
        let nz = (1.0 - (nx * nx + ny * ny).min(0.95)).sqrt();
        let l = (nx * nx + ny * ny + nz * nz).sqrt();
        [
            b8((nx / l * 0.5 + 0.5) * 255.0),
            b8((ny / l * 0.5 + 0.5) * 255.0),
        ]
    })
}

fn ao_fx(w: u32, h: u32) -> Vec<u8> {
    img(w, h, |x, y, u, v| {
        let c = 180.0 + 90.0 * (u * 6.0).sin() * (v * 6.0).cos() - 60.0 * (u - 0.5).abs();
        [if (28..=31).contains(&x) && (28..=31).contains(&y) {
            0
        } else if x < 6 && y < 6 {
            255
        } else {
            b8(c)
        }]
    })
}

#[test]
fn quality_enum_variant_exists() {
    assert_eq!(EncodeQuality::Fast, EncodeQuality::Fast);
}

#[test]
fn bcn_encoding_is_byte_deterministic() {
    let (alb, cut, sm) = (albedo_fx(64, 64), cutout_fx(64, 64), smooth_fx(64, 64));
    let (nrm, ao) = (normal_fx(64, 64), ao_fx(64, 64));
    assert_eq!(
        encode_bc1_rgba(&alb, 64, 64, false),
        encode_bc1_rgba(&alb, 64, 64, false)
    );
    assert_eq!(
        encode_bc1_rgba(&cut, 64, 64, true),
        encode_bc1_rgba(&cut, 64, 64, true)
    );
    assert_eq!(encode_bc3_rgba(&sm, 64, 64), encode_bc3_rgba(&sm, 64, 64));
    assert_eq!(encode_bc4_r(&ao, 64, 64), encode_bc4_r(&ao, 64, 64));
    assert_eq!(encode_bc5_rg(&nrm, 64, 64), encode_bc5_rg(&nrm, 64, 64));
}

#[test]
fn bcn_non_multiple_of_4_and_empty_dimensions() {
    assert!(encode_bc1_rgba(&[], 0, 0, false).is_empty());
    assert!(encode_bc3_rgba(&[], 0, 4).is_empty());
    assert!(encode_bc4_r(&[], 4, 0).is_empty());
    assert!(encode_bc5_rg(&[], 0, 0).is_empty());
    for (w, h) in [(1u32, 1u32), (2, 2), (3, 5), (67, 69)] {
        let blocks = w.div_ceil(4) as usize * h.div_ceil(4) as usize;
        let alb = albedo_fx(w, h);
        let sm = smooth_fx(w, h);
        let ao = ao_fx(w, h);
        let nrm = normal_fx(w, h);
        let bc1 = encode_bc1_rgba(&alb, w, h, false);
        let bc3 = encode_bc3_rgba(&sm, w, h);
        let bc4 = encode_bc4_r(&ao, w, h);
        let bc5 = encode_bc5_rg(&nrm, w, h);
        assert_eq!(bc1.len(), blocks * 8);
        assert_eq!(bc3.len(), blocks * 16);
        assert_eq!(bc4.len(), blocks * 8);
        assert_eq!(bc5.len(), blocks * 16);
        let d1 = dec_bc1(&bc1, w, h);
        let p = [
            psnr(&alb, &d1),
            psnr(&sm, &dec_bc3(&bc3, w, h)),
            psnr(&ao, &dec_bc4(&bc4, w, h)),
            psnr(&nrm, &dec_bc5(&bc5, w, h)),
        ];
        if (w, h) == (1, 1) {
            assert!(p.iter().all(|&v| v >= 40.0));
        } else if w >= 64 {
            assert!(p[0] >= 32.0 && p[1] >= 32.0 && p[2] >= 36.0 && p[3] >= 36.0);
        } else {
            assert!(p.iter().all(|&v| v >= 20.0) && d1.chunks_exact(4).all(|px| px[3] == 255));
        }
    }
}

#[test]
fn bcn_meets_psnr_floors_on_pbr_fixtures() {
    let (a, b, c) = (albedo_fx(64, 64), cutout_fx(64, 64), smooth_fx(64, 64));
    let (d, e) = (normal_fx(64, 64), ao_fx(64, 64));
    let dc = dec_bc1(&encode_bc1_rgba(&b, 64, 64, true), 64, 64);
    let da = dec_bc1(&encode_bc1_rgba(&a, 64, 64, false), 64, 64);
    let ok = b
        .chunks_exact(4)
        .zip(dc.chunks_exact(4))
        .all(|(s, t)| (s[3] >= 128) == (t[3] >= 128));
    assert!(psnr(&a, &da) >= 32.0 && psnr(&b, &dc) >= 32.0 && ok);
    assert!(psnr(&c, &dec_bc3(&encode_bc3_rgba(&c, 64, 64), 64, 64)) >= 32.0);
    assert!(psnr(&d, &dec_bc5(&encode_bc5_rg(&d, 64, 64), 64, 64)) >= 36.0);
    assert!(psnr(&e, &dec_bc4(&encode_bc4_r(&e, 64, 64), 64, 64)) >= 36.0);
}

#[test]
fn bcn_edge_cases_and_six_value_mode() {
    let solid = [120u8, 64, 200, 255].repeat(16);
    let d_solid = dec_bc1(&encode_bc1_rgba(&solid, 4, 4, false), 4, 4);
    assert!(d_solid.chunks_exact(4).all(|p| p[3] == 255) && psnr(&solid, &d_solid) >= 38.0);
    let clear = [90u8, 40, 10, 0].repeat(16);
    let d_clear = dec_bc1(&encode_bc1_rgba(&clear, 4, 4, true), 4, 4);
    assert!(d_clear.chunks_exact(4).all(|p| p == [0; 4]));
    let rg = [
        [255u8, 0, 0, 255],
        [0, 255, 0, 255],
        [170, 85, 0, 255],
        [85, 170, 0, 255],
    ];
    let rg_img: Vec<u8> = rg.into_iter().cycle().take(16).flatten().collect();
    let d_rg = dec_bc1(&encode_bc1_rgba(&rg_img, 4, 4, false), 4, 4);
    assert!(psnr(&rg_img, &d_rg) >= 42.0);
    let ext = [
        0u8, 255, 120, 124, 128, 132, 136, 140, 144, 148, 152, 156, 122, 130, 146, 154,
    ];
    let bc4 = encode_bc4_r(&ext, 4, 4);
    assert!(bc4[0] <= bc4[1] && psnr(&ext, &dec_bc4(&bc4, 4, 4)) >= 42.0);
}
