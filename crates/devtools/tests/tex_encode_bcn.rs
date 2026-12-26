use devtools::tex_encode::{
    EncodeQuality, encode_bc1_rgba, encode_bc3_rgba, encode_bc4_r, encode_bc5_rg,
};

fn rgb565_to_rgb8(c: u16) -> [u8; 3] {
    let r5 = ((c >> 11) & 0x1F) as u8;
    let g6 = ((c >> 5) & 0x3F) as u8;
    let b5 = (c & 0x1F) as u8;
    [
        (r5 << 3) | (r5 >> 2),
        (g6 << 2) | (g6 >> 4),
        (b5 << 3) | (b5 >> 2),
    ]
}

fn decode_bc1_block(block: &[u8]) -> [[u8; 4]; 16] {
    let c0 = u16::from_le_bytes([block[0], block[1]]);
    let c1 = u16::from_le_bytes([block[2], block[3]]);
    let bits = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
    let p0 = rgb565_to_rgb8(c0);
    let p1 = rgb565_to_rgb8(c1);
    let palette = if c0 > c1 {
        [
            [p0[0], p0[1], p0[2], 255],
            [p1[0], p1[1], p1[2], 255],
            [
                ((2 * u16::from(p0[0]) + u16::from(p1[0]) + 1) / 3) as u8,
                ((2 * u16::from(p0[1]) + u16::from(p1[1]) + 1) / 3) as u8,
                ((2 * u16::from(p0[2]) + u16::from(p1[2]) + 1) / 3) as u8,
                255,
            ],
            [
                ((u16::from(p0[0]) + 2 * u16::from(p1[0]) + 1) / 3) as u8,
                ((u16::from(p0[1]) + 2 * u16::from(p1[1]) + 1) / 3) as u8,
                ((u16::from(p0[2]) + 2 * u16::from(p1[2]) + 1) / 3) as u8,
                255,
            ],
        ]
    } else {
        [
            [p0[0], p0[1], p0[2], 255],
            [p1[0], p1[1], p1[2], 255],
            [
                (u16::from(p0[0]) + u16::from(p1[0])).div_ceil(2) as u8,
                (u16::from(p0[1]) + u16::from(p1[1])).div_ceil(2) as u8,
                (u16::from(p0[2]) + u16::from(p1[2])).div_ceil(2) as u8,
                255,
            ],
            [0, 0, 0, 0],
        ]
    };
    let mut out = [[0u8; 4]; 16];
    for (i, px) in out.iter_mut().enumerate() {
        *px = palette[((bits >> (i * 2)) & 3) as usize];
    }
    out
}

fn decode_bc4_block(block: &[u8]) -> [u8; 16] {
    let a0 = u16::from(block[0]);
    let a1 = u16::from(block[1]);
    let mut bits = 0u64;
    for i in 0..6 {
        bits |= u64::from(block[2 + i]) << (i * 8);
    }
    let palette = if a0 > a1 {
        [
            a0 as u8,
            a1 as u8,
            ((6 * a0 + a1 + 3) / 7) as u8,
            ((5 * a0 + 2 * a1 + 3) / 7) as u8,
            ((4 * a0 + 3 * a1 + 3) / 7) as u8,
            ((3 * a0 + 4 * a1 + 3) / 7) as u8,
            ((2 * a0 + 5 * a1 + 3) / 7) as u8,
            ((a0 + 6 * a1 + 3) / 7) as u8,
        ]
    } else {
        [
            a0 as u8,
            a1 as u8,
            ((4 * a0 + a1 + 2) / 5) as u8,
            ((3 * a0 + 2 * a1 + 2) / 5) as u8,
            ((2 * a0 + 3 * a1 + 2) / 5) as u8,
            ((a0 + 4 * a1 + 2) / 5) as u8,
            0,
            255,
        ]
    };
    let mut out = [0u8; 16];
    for (i, px) in out.iter_mut().enumerate() {
        *px = palette[((bits >> (i * 3)) & 7) as usize];
    }
    out
}

fn decode_bc1_image(data: &[u8], w: u32, h: u32) -> Vec<u8> {
    let bw = w.div_ceil(4) as usize;
    let mut out = vec![0u8; (w * h * 4) as usize];
    for by in 0..(h.div_ceil(4) as usize) {
        for bx in 0..bw {
            let block = decode_bc1_block(&data[(by * bw + bx) * 8..][..8]);
            for dy in 0..4usize {
                let y = by * 4 + dy;
                if y >= h as usize {
                    continue;
                }
                for dx in 0..4usize {
                    let x = bx * 4 + dx;
                    if x >= w as usize {
                        continue;
                    }
                    let dst = (y * w as usize + x) * 4;
                    out[dst..dst + 4].copy_from_slice(&block[dy * 4 + dx]);
                }
            }
        }
    }
    out
}

fn decode_bc3_image(data: &[u8], w: u32, h: u32) -> Vec<u8> {
    let bw = w.div_ceil(4) as usize;
    let mut out = vec![0u8; (w * h * 4) as usize];
    for by in 0..(h.div_ceil(4) as usize) {
        for bx in 0..bw {
            let base = (by * bw + bx) * 16;
            let alpha = decode_bc4_block(&data[base..base + 8]);
            let rgb = decode_bc1_block(&data[base + 8..base + 16]);
            for dy in 0..4usize {
                let y = by * 4 + dy;
                if y >= h as usize {
                    continue;
                }
                for dx in 0..4usize {
                    let x = bx * 4 + dx;
                    if x >= w as usize {
                        continue;
                    }
                    let dst = (y * w as usize + x) * 4;
                    let idx = dy * 4 + dx;
                    out[dst] = rgb[idx][0];
                    out[dst + 1] = rgb[idx][1];
                    out[dst + 2] = rgb[idx][2];
                    out[dst + 3] = alpha[idx];
                }
            }
        }
    }
    out
}

fn decode_bc4_image(data: &[u8], w: u32, h: u32) -> Vec<u8> {
    let bw = w.div_ceil(4) as usize;
    let mut out = vec![0u8; (w * h) as usize];
    for by in 0..(h.div_ceil(4) as usize) {
        for bx in 0..bw {
            let block = decode_bc4_block(&data[(by * bw + bx) * 8..][..8]);
            for dy in 0..4usize {
                let y = by * 4 + dy;
                if y >= h as usize {
                    continue;
                }
                for dx in 0..4usize {
                    let x = bx * 4 + dx;
                    if x >= w as usize {
                        continue;
                    }
                    out[y * w as usize + x] = block[dy * 4 + dx];
                }
            }
        }
    }
    out
}

fn decode_bc5_image(data: &[u8], w: u32, h: u32) -> Vec<u8> {
    let bw = w.div_ceil(4) as usize;
    let mut out = vec![0u8; (w * h * 2) as usize];
    for by in 0..(h.div_ceil(4) as usize) {
        for bx in 0..bw {
            let base = (by * bw + bx) * 16;
            let r = decode_bc4_block(&data[base..base + 8]);
            let g = decode_bc4_block(&data[base + 8..base + 16]);
            for dy in 0..4usize {
                let y = by * 4 + dy;
                if y >= h as usize {
                    continue;
                }
                for dx in 0..4usize {
                    let x = bx * 4 + dx;
                    if x >= w as usize {
                        continue;
                    }
                    let dst = (y * w as usize + x) * 2;
                    let idx = dy * 4 + dx;
                    out[dst] = r[idx];
                    out[dst + 1] = g[idx];
                }
            }
        }
    }
    out
}

fn psnr(src: &[u8], dst: &[u8]) -> f64 {
    assert_eq!(src.len(), dst.len());
    let sse: f64 = src
        .iter()
        .zip(dst.iter())
        .map(|(&a, &b)| {
            let d = f64::from(a) - f64::from(b);
            d * d
        })
        .sum();
    if sse == 0.0 {
        return f64::INFINITY;
    }
    let mse = sse / src.len() as f64;
    10.0 * ((255.0 * 255.0) / mse).log10()
}

fn make_albedo_fixture(w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let u = x as f32 / w as f32;
            let v = y as f32 / h as f32;
            let grain = (u * 18.0 + (v * 9.0).sin() * 1.4).sin() * 14.0;
            let panel = if ((x / 16) + (y / 16)) % 2 == 0 {
                22.0
            } else {
                -18.0
            };
            let r = (135.0 + 70.0 * u + grain + panel).clamp(0.0, 255.0) as u8;
            let g = (108.0 + 60.0 * v + grain * 0.8 + panel * 0.6).clamp(0.0, 255.0) as u8;
            let b = (82.0 + 48.0 * (1.0 - u) + 32.0 * v + panel * 0.4).clamp(0.0, 255.0) as u8;
            out.extend_from_slice(&[r, g, b, 255]);
        }
    }
    out
}

fn make_cutout_fixture(w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let dx = x as f32 - (w as f32 * 0.5);
            let dy = y as f32 - (h as f32 * 0.5);
            let dist = (dx * dx + dy * dy).sqrt();
            let lobe = 20.0 + 6.0 * (dx.atan2(dy) * 5.0).sin();
            if dist <= lobe {
                let u = x as f32 / w as f32;
                let v = y as f32 / h as f32;
                let r = (60.0 + 70.0 * u).clamp(0.0, 255.0) as u8;
                let g = (110.0 + 95.0 * v).clamp(0.0, 255.0) as u8;
                let b = (40.0 + 50.0 * (1.0 - v)).clamp(0.0, 255.0) as u8;
                out.extend_from_slice(&[r, g, b, 255]);
            } else {
                out.extend_from_slice(&[0, 0, 0, 0]);
            }
        }
    }
    out
}

fn make_smooth_alpha_fixture(w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let u = x as f32 / w as f32;
            let v = y as f32 / h as f32;
            let dx = u - 0.5;
            let dy = v - 0.5;
            let rad = (dx * dx + dy * dy).sqrt();
            let r = (90.0 + 130.0 * u + 20.0 * (v * 12.0).sin()).clamp(0.0, 255.0) as u8;
            let g = (120.0 + 100.0 * v + 18.0 * (u * 10.0).cos()).clamp(0.0, 255.0) as u8;
            let b = (170.0 - 90.0 * u + 50.0 * v).clamp(0.0, 255.0) as u8;
            let a = ((1.0 - rad * 2.1) * 290.0).clamp(0.0, 255.0) as u8;
            out.extend_from_slice(&[r, g, b, a]);
        }
    }
    out
}

fn make_normal_rg_fixture(w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((w * h * 2) as usize);
    for y in 0..h {
        for x in 0..w {
            let u = x as f32 / w as f32;
            let v = y as f32 / h as f32;
            let tau = std::f32::consts::TAU;
            let nx =
                0.45 * (u * tau * 2.0).cos() * (v * tau * 2.0).sin() + 0.12 * (u * tau * 5.0).sin();
            let ny =
                0.45 * (u * tau * 2.0).sin() * (v * tau * 2.0).cos() + 0.12 * (v * tau * 5.0).cos();
            let nz = (1.0 - (nx * nx + ny * ny).min(0.95)).sqrt();
            let len = (nx * nx + ny * ny + nz * nz).sqrt();
            let r = ((nx / len * 0.5 + 0.5) * 255.0).clamp(0.0, 255.0) as u8;
            let g = ((ny / len * 0.5 + 0.5) * 255.0).clamp(0.0, 255.0) as u8;
            out.extend_from_slice(&[r, g]);
        }
    }
    out
}

fn make_ao_fixture(w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            let u = x as f32 / w as f32;
            let v = y as f32 / h as f32;
            let cavity = 180.0 + 90.0 * (u * 6.0).sin() * (v * 6.0).cos() - 60.0 * (u - 0.5).abs();
            let val = if (28..=31).contains(&x) && (28..=31).contains(&y) {
                0
            } else if (x < 6) && (y < 6) {
                255
            } else {
                cavity.clamp(0.0, 255.0) as u8
            };
            out.push(val);
        }
    }
    out
}

#[test]
fn quality_enum_variant_exists() {
    assert_eq!(EncodeQuality::Fast, EncodeQuality::Fast);
}

#[test]
fn bcn_encoding_is_byte_deterministic() {
    let albedo = make_albedo_fixture(64, 64);
    let cutout = make_cutout_fixture(64, 64);
    let smooth = make_smooth_alpha_fixture(64, 64);
    let normal = make_normal_rg_fixture(64, 64);
    let ao = make_ao_fixture(64, 64);

    assert_eq!(
        encode_bc1_rgba(&albedo, 64, 64, false),
        encode_bc1_rgba(&albedo, 64, 64, false)
    );
    assert_eq!(
        encode_bc1_rgba(&cutout, 64, 64, true),
        encode_bc1_rgba(&cutout, 64, 64, true)
    );
    assert_eq!(
        encode_bc3_rgba(&smooth, 64, 64),
        encode_bc3_rgba(&smooth, 64, 64)
    );
    assert_eq!(encode_bc4_r(&ao, 64, 64), encode_bc4_r(&ao, 64, 64));
    assert_eq!(
        encode_bc5_rg(&normal, 64, 64),
        encode_bc5_rg(&normal, 64, 64)
    );
}

#[test]
fn bcn_non_multiple_of_4_and_empty_dimensions() {
    assert!(encode_bc1_rgba(&[], 0, 0, false).is_empty());
    assert!(encode_bc3_rgba(&[], 0, 4).is_empty());
    assert!(encode_bc4_r(&[], 4, 0).is_empty());
    assert!(encode_bc5_rg(&[], 0, 0).is_empty());

    for (w, h) in [(1u32, 1u32), (2, 2), (3, 5), (67, 69)] {
        let blocks = w.div_ceil(4) as usize * h.div_ceil(4) as usize;
        let albedo = make_albedo_fixture(w, h);
        let smooth = make_smooth_alpha_fixture(w, h);
        let ao = make_ao_fixture(w, h);
        let normal = make_normal_rg_fixture(w, h);

        let bc1 = encode_bc1_rgba(&albedo, w, h, false);
        let bc3 = encode_bc3_rgba(&smooth, w, h);
        let bc4 = encode_bc4_r(&ao, w, h);
        let bc5 = encode_bc5_rg(&normal, w, h);

        assert_eq!(bc1.len(), blocks * 8);
        assert_eq!(bc3.len(), blocks * 16);
        assert_eq!(bc4.len(), blocks * 8);
        assert_eq!(bc5.len(), blocks * 16);

        let p1 = psnr(&albedo, &decode_bc1_image(&bc1, w, h));
        let p3 = psnr(&smooth, &decode_bc3_image(&bc3, w, h));
        let p4 = psnr(&ao, &decode_bc4_image(&bc4, w, h));
        let p5 = psnr(&normal, &decode_bc5_image(&bc5, w, h));
        if w == 1 && h == 1 {
            assert!(p1 >= 40.0 && p3 >= 40.0 && p4 >= 40.0 && p5 >= 40.0);
        } else if w >= 64 {
            assert!(p1 >= 32.0, "BC1 {w}x{h} PSNR {p1:.2} dB");
            assert!(p3 >= 32.0, "BC3 {w}x{h} PSNR {p3:.2} dB");
            assert!(p4 >= 36.0, "BC4 {w}x{h} PSNR {p4:.2} dB");
            assert!(p5 >= 36.0, "BC5 {w}x{h} PSNR {p5:.2} dB");
        } else {
            assert!(p1 >= 20.0 && p3 >= 20.0 && p4 >= 20.0 && p5 >= 20.0);
            assert!(
                decode_bc1_image(&bc1, w, h)
                    .chunks_exact(4)
                    .all(|px| px[3] == 255)
            );
        }
        eprintln!("DIMS {w}x{h}: BC1={p1:.2} BC3={p3:.2} BC4={p4:.2} BC5={p5:.2}");
    }
}

#[test]
fn bcn_meets_psnr_floors_on_pbr_fixtures() {
    let albedo = make_albedo_fixture(64, 64);
    let bc1 = encode_bc1_rgba(&albedo, 64, 64, false);
    let bc1_dec = decode_bc1_image(&bc1, 64, 64);
    let albedo_psnr = psnr(&albedo, &bc1_dec);
    assert!(
        albedo_psnr >= 32.0,
        "BC1 albedo PSNR too low: {albedo_psnr:.2} dB"
    );

    let cutout = make_cutout_fixture(64, 64);
    let bc1_cut = encode_bc1_rgba(&cutout, 64, 64, true);
    let bc1_cut_dec = decode_bc1_image(&bc1_cut, 64, 64);
    let cutout_psnr = psnr(&cutout, &bc1_cut_dec);
    assert!(
        cutout_psnr >= 32.0,
        "BC1 cutout PSNR too low: {cutout_psnr:.2} dB"
    );
    for (s, d) in cutout.chunks_exact(4).zip(bc1_cut_dec.chunks_exact(4)) {
        assert_eq!(s[3] >= 128, d[3] >= 128, "cutout alpha mismatch");
    }

    let smooth = make_smooth_alpha_fixture(64, 64);
    let bc3 = encode_bc3_rgba(&smooth, 64, 64);
    let bc3_dec = decode_bc3_image(&bc3, 64, 64);
    let smooth_psnr = psnr(&smooth, &bc3_dec);
    assert!(
        smooth_psnr >= 32.0,
        "BC3 smooth-alpha PSNR too low: {smooth_psnr:.2} dB"
    );

    let normal = make_normal_rg_fixture(64, 64);
    let bc5 = encode_bc5_rg(&normal, 64, 64);
    let bc5_dec = decode_bc5_image(&bc5, 64, 64);
    let normal_psnr = psnr(&normal, &bc5_dec);
    assert!(
        normal_psnr >= 36.0,
        "BC5 normal PSNR too low: {normal_psnr:.2} dB"
    );

    let ao = make_ao_fixture(64, 64);
    let bc4 = encode_bc4_r(&ao, 64, 64);
    let bc4_dec = decode_bc4_image(&bc4, 64, 64);
    let ao_psnr = psnr(&ao, &bc4_dec);
    assert!(ao_psnr >= 36.0, "BC4 AO PSNR too low: {ao_psnr:.2} dB");

    eprintln!(
        "MEASURED PSNRs: BC1 albedo={albedo_psnr:.2} dB, BC1 cutout={cutout_psnr:.2} dB, \
         BC3 smooth={smooth_psnr:.2} dB, BC5 normal={normal_psnr:.2} dB, BC4 AO={ao_psnr:.2} dB"
    );
}

#[test]
fn bcn_constant_equal_endpoints_and_bc4_six_value_mode() {
    let solid = [120u8, 64, 200, 255].repeat(16);
    let bc1_solid = encode_bc1_rgba(&solid, 4, 4, false);
    let dec_solid = decode_bc1_image(&bc1_solid, 4, 4);
    assert!(dec_solid.chunks_exact(4).all(|p| p[3] == 255));
    assert!(psnr(&solid, &dec_solid) >= 38.0);

    let clear = [90u8, 40, 10, 0].repeat(16);
    let bc1_clear = encode_bc1_rgba(&clear, 4, 4, true);
    let dec_clear = decode_bc1_image(&bc1_clear, 4, 4);
    assert!(dec_clear.chunks_exact(4).all(|p| p == [0, 0, 0, 0]));

    let extreme_ao = [
        0u8, 255, 120, 124, 128, 132, 136, 140, 144, 148, 152, 156, 122, 130, 146, 154,
    ];
    let bc4 = encode_bc4_r(&extreme_ao, 4, 4);
    assert!(
        bc4[0] <= bc4[1],
        "expected 6-value+0/255 mode when 0 and 255 extremes dominate"
    );
    let dec_ao = decode_bc4_image(&bc4, 4, 4);
    let extreme_psnr = psnr(&extreme_ao, &dec_ao);
    assert!(
        extreme_psnr >= 42.0,
        "BC4 6-value mode PSNR too low: {extreme_psnr:.2} dB"
    );
}
