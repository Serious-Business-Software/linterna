use assets3d::extract::ModelSimData;
use assets3d::forward::AuthoredForward;
use assets3d::l3d2_meta::{
    L3d2MaterialMeta, L3d2Meta, L3d2MipSlice, L3d2SubmeshMeta, L3d2TexDesc, LodRange3d,
};
use assets3d::l3d2_morph::{L3d2CookedInput, encode_l3d2};
use assets3d::l3d2_sim::L3dSimBundle;
use assets3d::l3d2_types::{
    ChunkCodec, IndexWidth, L3d2Profile, L3dStaticVertex, MipKind, TexFormat, VertexFormatId,
};
use assets3d::material::{MaterialAsset3d, UvTransform3d};
use fixed::{Aabb3, Fx, Vec3Fx};
use game::d3::{
    AlphaMode3d, Camera3d, DrawItem3d, DrawList3d, Environment3d, Light3dKind, Mesh3dId, ModelPack,
    Pose3d, Projection3d, Sky3d, Tonemap3d,
};
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
use render::d3::{decode_block_mip, encode_qtangent_render};
use render::gpu::{Gpu, compressed_features_for};
use wgpu::{Features, TextureFormat};

fn wp(x: f32, y: f32, z: f32) -> fixed::WorldPos3 {
    let f = |v: f32| Fx((v * 65536.0).round() as i32);
    fixed::WorldPos3::from_units(f(x), f(y), f(z))
}

fn pack_565(rgb: [u8; 3]) -> u16 {
    ((u16::from(rgb[0]) >> 3) << 11) | ((u16::from(rgb[1]) >> 2) << 5) | (u16::from(rgb[2]) >> 3)
}

fn bc1_block(c0: [u8; 3], c1: [u8; 3], punch: bool, idx: u32) -> [u8; 8] {
    let (mut a, mut b) = (pack_565(c0), pack_565(c1));
    if (punch && a > b) || (!punch && a <= b) {
        core::mem::swap(&mut a, &mut b);
    }
    if !punch && a == b {
        a = a.saturating_add(1);
    }
    let ([a0, a1], [b0, b1], [i0, i1, i2, i3]) =
        (a.to_le_bytes(), b.to_le_bytes(), idx.to_le_bytes());
    [a0, a1, b0, b1, i0, i1, i2, i3]
}

fn bc4_block(v0: u8, v1: u8, idx48: u64) -> [u8; 8] {
    let b = idx48.to_le_bytes();
    [v0, v1, b[0], b[1], b[2], b[3], b[4], b[5]]
}

fn eac_block(base: u8, mult: u8, tbl: u8, idx: [u8; 16]) -> [u8; 8] {
    let mut w = (u64::from(base) << 56) | (u64::from(mult) << 52) | (u64::from(tbl) << 48);
    for (i, &k) in idx.iter().enumerate() {
        w |= u64::from(k & 7) << (45 - 3 * i);
    }
    w.to_be_bytes()
}

fn etc2_indiv(
    c0: [u8; 3],
    c1: [u8; 3],
    cw0: u8,
    cw1: u8,
    flip: bool,
    msb: u16,
    lsb: u16,
) -> [u8; 8] {
    let b = [0, 1, 2].map(|i| ((c0[i] >> 4) << 4) | (c1[i] >> 4));
    let b3 = (cw0 << 5) | (cw1 << 2) | u8::from(flip);
    let ([m0, m1], [l0, l1]) = (msb.to_be_bytes(), lsb.to_be_bytes());
    [b[0], b[1], b[2], b3, m0, m1, l0, l1]
}

fn etc2_diff(
    c0: [u8; 3],
    d: [i8; 3],
    cw: [u8; 2],
    bit33: bool,
    flip: bool,
    msb: u16,
    lsb: u16,
) -> [u8; 8] {
    let b = [0, 1, 2].map(|i| ((c0[i] & 31) << 3) | ((d[i] as u8) & 7));
    let b3 = (cw[0] << 5) | (cw[1] << 2) | (u8::from(bit33) << 1) | u8::from(flip);
    let ([m0, m1], [l0, l1]) = (msb.to_be_bytes(), lsb.to_be_bytes());
    [b[0], b[1], b[2], b3, m0, m1, l0, l1]
}

fn etc2_solid(rgb: [u8; 3], punch: bool, alpha_zero: bool) -> [u8; 8] {
    let c0 = rgb.map(|c| c >> 3);
    let (msb, lsb) = if punch && alpha_zero {
        (0xFFFF, 0)
    } else {
        (0, 0)
    };
    etc2_diff(
        c0,
        [0, 0, 0],
        [0, 0],
        !punch || !alpha_zero,
        false,
        msb,
        lsb,
    )
}

fn encode_solid_or_2col(fmt: TexFormat, rgba: &[u8], w: u32, h: u32) -> Vec<u8> {
    let (bw, bh) = (w.div_ceil(4) as usize, h.div_ceil(4) as usize);
    let mut out = Vec::new();
    for by in 0..bh {
        for bx in 0..bw {
            let sample = |dx: usize, dy: usize| {
                let x = (bx * 4 + dx).min(w as usize - 1);
                let y = (by * 4 + dy).min(h as usize - 1);
                let o = (y * w as usize + x) * 4;
                [rgba[o], rgba[o + 1], rgba[o + 2], rgba[o + 3]]
            };
            let p0 = sample(0, 0);
            let punch = matches!(fmt, TexFormat::Bc1Srgb | TexFormat::Etc2Rgb8A1Srgb)
                && (0..4).any(|dy| (0..4).any(|dx| sample(dx, dy)[3] < 128));
            let mut idx_bc = 0u32;
            let mut a_zero = p0[3] < 128;
            for dy in 0..4 {
                for dx in 0..4 {
                    if punch && sample(dx, dy)[3] < 128 {
                        idx_bc |= 3 << ((dy * 4 + dx) * 2);
                        a_zero = true;
                    }
                }
            }
            let r_blk = |v: u8| bc4_block(v, v, 0);
            let r11_blk = |v: u8| {
                let base = ((u32::from(v) * 2047 + 127) / 255).saturating_sub(4) / 8;
                eac_block(base.min(255) as u8, 0, 13, [4; 16])
            };
            match fmt {
                TexFormat::Bc1Srgb => out.extend(bc1_block(
                    [p0[0], p0[1], p0[2]],
                    [p0[0], p0[1], p0[2]],
                    punch,
                    idx_bc,
                )),
                TexFormat::Bc3Srgb => {
                    out.extend(r_blk(p0[3]));
                    out.extend(bc1_block(
                        [p0[0], p0[1], p0[2]],
                        [p0[0], p0[1], p0[2]],
                        false,
                        0,
                    ));
                }
                TexFormat::Bc4 => out.extend(r_blk(p0[0])),
                TexFormat::Bc5 => {
                    out.extend(r_blk(p0[0]));
                    out.extend(r_blk(p0[1]));
                }
                TexFormat::Etc2Rgb8Srgb => {
                    out.extend(etc2_solid([p0[0], p0[1], p0[2]], false, false))
                }
                TexFormat::Etc2Rgb8A1Srgb => {
                    if punch {
                        let (mut msb, mut lsb) = (0u16, 0u16);
                        let mut lit = p0;
                        for dx in 0..4 {
                            for dy in 0..4 {
                                let p = sample(dx, dy);
                                if p[3] >= 128 {
                                    lit = p;
                                } else {
                                    msb |= 1 << (dx * 4 + dy);
                                }
                                lsb |= 0;
                            }
                        }
                        let c0 = [lit[0], lit[1], lit[2]].map(|c| c >> 3);
                        out.extend(etc2_diff(c0, [0, 0, 0], [0, 0], false, false, msb, lsb));
                    } else {
                        out.extend(etc2_solid([p0[0], p0[1], p0[2]], true, a_zero));
                    }
                }
                TexFormat::Etc2Rgba8Srgb => {
                    out.extend(eac_block(p0[3], 0, 0, [0; 16]));
                    out.extend(etc2_solid([p0[0], p0[1], p0[2]], false, false));
                }
                TexFormat::EacR11 => out.extend(r11_blk(p0[0])),
                TexFormat::EacRg11 => {
                    out.extend(r11_blk(p0[0]));
                    out.extend(r11_blk(p0[1]));
                }
                _ => panic!("expected compressed format"),
            }
        }
    }
    out
}

#[test]
fn decode_block_mip_covers_all_formats_modes_odd_sizes_and_errors() {
    let all = [
        (
            TexFormat::Bc1Srgb,
            8usize,
            TextureFormat::Rgba8UnormSrgb,
            4usize,
        ),
        (TexFormat::Bc3Srgb, 16, TextureFormat::Rgba8UnormSrgb, 4),
        (TexFormat::Bc4, 8, TextureFormat::R8Unorm, 1),
        (TexFormat::Bc5, 16, TextureFormat::Rg8Unorm, 2),
        (TexFormat::Etc2Rgb8Srgb, 8, TextureFormat::Rgba8UnormSrgb, 4),
        (
            TexFormat::Etc2Rgb8A1Srgb,
            8,
            TextureFormat::Rgba8UnormSrgb,
            4,
        ),
        (
            TexFormat::Etc2Rgba8Srgb,
            16,
            TextureFormat::Rgba8UnormSrgb,
            4,
        ),
        (TexFormat::EacR11, 8, TextureFormat::R8Unorm, 1),
        (TexFormat::EacRg11, 16, TextureFormat::Rg8Unorm, 2),
    ];
    for (fmt, bsz, expect_fmt, ch) in all {
        for (w, h) in [(1u32, 1u32), (2, 2), (3, 5), (4, 4), (8, 8)] {
            let nb = w.div_ceil(4) as usize * h.div_ceil(4) as usize;
            let src = vec![0u8; nb * bsz];
            let (got_fmt, px) = decode_block_mip(fmt, &src, w, h).expect("decode ok");
            assert_eq!(got_fmt, expect_fmt);
            assert_eq!(px.len(), (w * h) as usize * ch, "{fmt:?} {w}x{h}");
        }
        assert!(decode_block_mip(fmt, &[], 0, 4).is_err());
        assert!(decode_block_mip(fmt, &[], 4, 0).is_err());
        assert!(decode_block_mip(fmt, &vec![0u8; bsz - 1], 4, 4).is_err());
        assert!(decode_block_mip(fmt, &vec![0u8; bsz + 1], 4, 4).is_err());
    }
    assert!(decode_block_mip(TexFormat::Rgba8Srgb, &[0; 64], 4, 4).is_err());
    assert!(decode_block_mip(TexFormat::R8, &[0; 16], 4, 4).is_err());

    // BC1 4-color mode (c0 > c1, indices 0..=3 interpolate with opaque alpha)
    let bc1_4 = [0x00, 0xF8, 0x1F, 0x00, 0b11_10_01_00, 0, 0, 0];
    let (_, d1_4) = decode_block_mip(TexFormat::Bc1Srgb, &bc1_4, 4, 4).expect("bc1 4-col");
    assert_eq!(
        &d1_4[0..16],
        &[
            255, 0, 0, 255, 0, 0, 255, 255, 170, 0, 85, 255, 85, 0, 170, 255
        ]
    );
    // BC1 3-color punchthrough alpha (c0 <= c1, index 3 = transparent black)
    let bc1_p = bc1_block([255, 0, 0], [0, 0, 255], true, 3);
    let (_, d1p) = decode_block_mip(TexFormat::Bc1Srgb, &bc1_p, 4, 4).expect("bc1 punch");
    assert_eq!(&d1p[0..4], &[0, 0, 0, 0]);
    assert_eq!(d1p[7], 255);
    // BC3 ALWAYS uses 4-color RGB interpolation even when c0 < c1, paired with BC4 alpha.
    let mut bc3_blk = [0u8; 16];
    bc3_blk[..8].copy_from_slice(&bc4_block(200, 40, (1 << 3) | (2 << 6) | (7 << 9)));
    bc3_blk[8..].copy_from_slice(&[0x1F, 0x00, 0x00, 0xF8, 0b11_10_01_00, 0, 0, 0]);
    let (_, d3) = decode_block_mip(TexFormat::Bc3Srgb, &bc3_blk, 4, 4).expect("bc3 c0<c1");
    assert_eq!(
        &d3[0..16],
        &[
            0, 0, 255, 200, 255, 0, 0, 40, 85, 0, 170, 177, 170, 0, 85, 63
        ]
    );
    // BC4 6-value mode (a0 <= a1, indices 6 -> 0, 7 -> 255)
    let bc4_6 = bc4_block(80, 160, 6 | (7 << 3));
    let (_, d4) = decode_block_mip(TexFormat::Bc4, &bc4_6, 4, 4).expect("bc4 6-val");
    assert_eq!((d4[0], d4[1], d4[2]), (0, 255, 80));
    // BC5 R/G channel separation
    let mut bc5_blk = [0u8; 16];
    bc5_blk[..8].copy_from_slice(&bc4_block(220, 220, 0));
    bc5_blk[8..].copy_from_slice(&bc4_block(30, 30, 0));
    let (_, d5) = decode_block_mip(TexFormat::Bc5, &bc5_blk, 4, 4).expect("bc5 rg");
    assert_eq!((&d5[0..2], &d5[30..32]), (&[220, 30][..], &[220, 30][..]));

    // ETC2 column-major order check: x=3,y=0 (i=12) must land at pixel (3,0), not (0,3)
    let indiv = etc2_indiv([0, 0, 0], [240, 240, 240], 0, 0, false, 0, 0);
    let (_, di) = decode_block_mip(TexFormat::Etc2Rgb8Srgb, &indiv, 4, 4).expect("etc2 indiv");
    assert!(di[3 * 4] > 200 && di[3 * 4 * 4] < 30, "column-major broken");
    // ETC2 T-mode (r=0, dr=-4 overflows): r1=0,g1=0xF,b1=0, r2=0xF,g2=0,b2=0xF, d=3 (idx 0)
    let t_blk = [0x04, 0xF0, 0xF0, 0xF2, 0x00, 0x00, 0x00, 0x00];
    let (_, dt) = decode_block_mip(TexFormat::Etc2Rgb8Srgb, &t_blk, 4, 4).expect("etc2 T");
    assert_eq!(&dt[0..4], &[0, 255, 0, 255]);
    // ETC2 H-mode (r valid, g=0 dg=-4 overflows): r1=0,g1=0,b1=0, r2=0xF,g2=0xF,b2=0xF, d=3 (c1<c2)
    let h_blk = [0x00, 0x04, 0x7F, 0xFA, 0x00, 0x00, 0x00, 0x00];
    let (_, dh) = decode_block_mip(TexFormat::Etc2Rgb8Srgb, &h_blk, 4, 4).expect("etc2 H");
    assert_eq!(&dh[0..4], &[3, 3, 3, 255]);
    // ETC2 Planar mode (b overflow): o=(0,0,0), h=(63,0,0), v=(0,127,0)
    let p_blk: [u8; 8] = [0x00, 0x00, 0x04, 0x7F, 0x00, 0x00, 0x1F, 0xC0];
    let (_, dp) = decode_block_mip(TexFormat::Etc2Rgb8Srgb, &p_blk, 4, 4).expect("etc2 planar");
    assert!(dp[3 * 4] > 170 && dp[3 * 4 * 4 + 1] > 170 && dp[3] == 255);
    // ETC2 RGB8A1 punchthrough (opaque=0, msb bit 0 set => idx 2 transparent)
    let a1 = etc2_diff([16, 16, 16], [0, 0, 0], [0, 0], false, false, 1, 0);
    let (_, da1) = decode_block_mip(TexFormat::Etc2Rgb8A1Srgb, &a1, 4, 4).expect("etc2 a1");
    assert_eq!(&da1[0..4], &[0, 0, 0, 0]);
    assert_eq!(da1[7], 255);
    // ETC2 RGBA8 (EAC 8-bit alpha + ETC2 RGB8)
    let mut rgba_idx = [0u8; 16];
    rgba_idx[1] = 4;
    let mut etc_rgba = [0u8; 16];
    etc_rgba[..8].copy_from_slice(&eac_block(180, 2, 0, rgba_idx));
    etc_rgba[8..].copy_from_slice(&etc2_solid([200, 100, 40], false, false));
    let (_, drgba) =
        decode_block_mip(TexFormat::Etc2Rgba8Srgb, &etc_rgba, 4, 4).expect("etc2 rgba8");
    assert_eq!(&drgba[0..4], &[208, 101, 43, 174]);
    assert_eq!(&drgba[16..20], &[208, 101, 43, 184]);
    // EAC R11 mult=0 vs mult>0 and RG11 channel separation
    let eac0 = eac_block(100, 0, 13, [4; 16]);
    let (_, dr0) = decode_block_mip(TexFormat::EacR11, &eac0, 4, 4).expect("eac r11 m0");
    assert_eq!(dr0[0], 100);
    let eac1 = eac_block(100, 2, 0, [4; 16]);
    let (_, dr1) = decode_block_mip(TexFormat::EacR11, &eac1, 4, 4).expect("eac r11 m2");
    assert!(dr1[0] > 100);
    let r11_of = |v: u8| {
        let base = ((u32::from(v) * 2047 + 127) / 255).saturating_sub(4) / 8;
        eac_block(base.min(255) as u8, 0, 13, [4; 16])
    };
    let mut eac_rg = [0u8; 16];
    eac_rg[..8].copy_from_slice(&r11_of(210));
    eac_rg[8..].copy_from_slice(&r11_of(45));
    let (_, drg) = decode_block_mip(TexFormat::EacRg11, &eac_rg, 4, 4).expect("eac rg11");
    assert_eq!((&drg[0..2], &drg[30..32]), (&[210, 44][..], &[210, 44][..]));
}

fn push_tex_chain(
    rgba: &[u8],
    w: u32,
    h: u32,
    fmt: TexFormat,
    kind: MipKind,
    mr_rg: bool,
    texd: &mut Vec<u8>,
) -> L3d2TexDesc {
    let (mut cw, mut ch, levels) = (w, h, w.max(h).ilog2() + 1);
    let mut mips = Vec::new();
    for lvl in 0..levels {
        while !texd.len().is_multiple_of(4) {
            texd.push(0);
        }
        let off = texd.len() as u32;
        let cur: Vec<u8> = (0..(cw * ch) as usize)
            .flat_map(|i| {
                let x = (i % cw as usize) * (w as usize / cw as usize);
                let y = (i / cw as usize) * (h as usize / ch as usize);
                let o = (y * w as usize + x) * 4;
                [rgba[o], rgba[o + 1], rgba[o + 2], rgba[o + 3]]
            })
            .collect();
        match fmt {
            TexFormat::R8 => texd.extend(cur.chunks_exact(4).map(|p| p[0])),
            TexFormat::Rg8 if mr_rg => cur.chunks_exact(4).for_each(|p| texd.extend([p[1], p[2]])),
            TexFormat::Rg8 => cur.chunks_exact(4).for_each(|p| texd.extend([p[0], p[1]])),
            TexFormat::Rgba8Srgb | TexFormat::Rgba8 => texd.extend_from_slice(&cur),
            _ => {
                let remapped: Vec<u8> = if mr_rg {
                    cur.chunks_exact(4)
                        .flat_map(|p| [p[1], p[2], 0, 255])
                        .collect()
                } else {
                    cur
                };
                texd.extend(encode_solid_or_2col(fmt, &remapped, cw, ch));
            }
        }
        mips.push(L3d2MipSlice {
            byte_offset: off,
            byte_len: texd.len() as u32 - off,
            width: cw as u16,
            height: ch as u16,
        });
        if lvl + 1 < levels {
            (cw, ch) = ((cw / 2).max(1), (ch / 2).max(1));
        }
    }
    L3d2TexDesc {
        width: w as u16,
        height: h as u16,
        format: fmt,
        mip_kind: kind,
        mips,
    }
}

fn build_pack(profile: L3d2Profile, odd_base: bool) -> &'static ModelPack {
    let (w, h) = if odd_base { (3u32, 5u32) } else { (8u32, 8u32) };
    let (mut bc, mut nm, mut mr, mut ao) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for y in 0..h {
        for x in 0..w {
            let cut = x < 4 && y == 0 && !odd_base;
            bc.extend_from_slice(&[
                if x < 4 { 216 } else { 88 },
                168,
                if y < 4 { 192 } else { 96 },
                if cut { 0 } else { 255 },
            ]);
            nm.extend_from_slice(&[if x < 4 { 160 } else { 96 }, 128, 250, 255]);
            mr.extend_from_slice(&[0, 150, if x < 4 { 40 } else { 210 }, 255]);
            let a = if x < 4 { 140 } else { 235 };
            ao.extend_from_slice(&[a, a, a, 255]);
        }
    }
    let fmts = match profile {
        L3d2Profile::Portable => [
            TexFormat::Rgba8Srgb,
            TexFormat::Rg8,
            TexFormat::Rg8,
            TexFormat::R8,
        ],
        L3d2Profile::DesktopBc => [
            TexFormat::Bc1Srgb,
            TexFormat::Bc5,
            TexFormat::Bc5,
            TexFormat::Bc4,
        ],
        L3d2Profile::MobileEtc2 => [
            TexFormat::Etc2Rgb8A1Srgb,
            TexFormat::EacRg11,
            TexFormat::EacRg11,
            TexFormat::EacR11,
        ],
    };
    let mut texd = Vec::new();
    let textures = vec![
        push_tex_chain(&bc, w, h, fmts[0], MipKind::CutOut, false, &mut texd),
        push_tex_chain(&nm, w, h, fmts[1], MipKind::Normal, false, &mut texd),
        push_tex_chain(&mr, w, h, fmts[2], MipKind::Linear, true, &mut texd),
        push_tex_chain(&ao, w, h, fmts[3], MipKind::Linear, false, &mut texd),
    ];
    let q_pos = encode_qtangent_render([0.0, 0.0, 1.0], [1.0, 0.0, 0.0, 1.0]);
    let q_neg = encode_qtangent_render([0.0, 0.0, 1.0], [1.0, 0.0, 0.0, -1.0]);
    let verts = [
        L3dStaticVertex {
            pos: [-1.0f32, -0.8, 0.0].map(f32::to_bits),
            qtangent: q_pos,
            color: [255; 4],
            uv0: [0.0f32, 1.0].map(f32::to_bits),
        },
        L3dStaticVertex {
            pos: [0.0f32, -0.8, 0.0].map(f32::to_bits),
            qtangent: q_pos,
            color: [255; 4],
            uv0: [0.5f32, 1.0].map(f32::to_bits),
        },
        L3dStaticVertex {
            pos: [0.0f32, 0.8, 0.0].map(f32::to_bits),
            qtangent: q_pos,
            color: [255; 4],
            uv0: [0.5f32, 0.0].map(f32::to_bits),
        },
        L3dStaticVertex {
            pos: [-1.0f32, 0.8, 0.0].map(f32::to_bits),
            qtangent: q_pos,
            color: [255; 4],
            uv0: [0.0f32, 0.0].map(f32::to_bits),
        },
        L3dStaticVertex {
            pos: [0.0f32, -0.8, 0.0].map(f32::to_bits),
            qtangent: q_neg,
            color: [255; 4],
            uv0: [0.5f32, 1.0].map(f32::to_bits),
        },
        L3dStaticVertex {
            pos: [1.0f32, -0.8, 0.0].map(f32::to_bits),
            qtangent: q_neg,
            color: [255; 4],
            uv0: [1.0f32, 1.0].map(f32::to_bits),
        },
        L3dStaticVertex {
            pos: [1.0f32, 0.8, 0.0].map(f32::to_bits),
            qtangent: q_neg,
            color: [255; 4],
            uv0: [1.0f32, 0.0].map(f32::to_bits),
        },
        L3dStaticVertex {
            pos: [0.0f32, 0.8, 0.0].map(f32::to_bits),
            qtangent: q_neg,
            color: [255; 4],
            uv0: [0.5f32, 0.0].map(f32::to_bits),
        },
    ];
    let idx: Vec<u16> = vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7];
    let mat = MaterialAsset3d {
        base_color: Rgba::new(255, 255, 255, 255),
        metallic: 255,
        roughness: 255,
        emissive: Rgba::new(0, 0, 0, 255),
        emissive_strength: Fx::ZERO,
        alpha_mode: AlphaMode3d::Mask { cutoff: 128 },
        double_sided: false,
        unlit: false,
        uv_transform: UvTransform3d::default(),
        base_color_tex: Some(0),
        normal_tex: Some(1),
        metallic_roughness_tex: Some(2),
        occlusion_tex: Some(3),
        emissive_tex: None,
    };
    let sim = ModelSimData {
        authored_forward: AuthoredForward::NegZ,
        bounds: Aabb3::from_center_half_extents(Vec3Fx::ZERO, Vec3Fx::splat(Fx::from_int(2))),
        sockets: Vec::new(),
        equipment_sets: Vec::new(),
        submesh_groups: vec![0],
        colliders: Vec::new(),
    };
    let blob = encode_l3d2(&L3d2CookedInput {
        profile,
        render_fingerprint: [profile as u8; 32],
        sim: L3dSimBundle {
            sim_fingerprint: [1; 32],
            sim,
            skins: Vec::new(),
            clips: Vec::new(),
            morph_count: 0,
            default_morph_weights: Vec::new(),
        },
        meta: L3d2Meta {
            submeshes: vec![L3d2SubmeshMeta {
                name: "q".into(),
                part_order: None,
                group: 0,
                material: Some(0),
                skin: None,
                bone_palette: Vec::new(),
                vertex_format: VertexFormatId::Static32,
                vertex_offset: 0,
                vertex_count: verts.len() as u32,
                index_width: IndexWidth::U16,
                index_byte_offset: 0,
                lods: vec![LodRange3d {
                    index_offset: 0,
                    index_count: idx.len() as u32,
                    max_screen_error_px: 0,
                    min_distance_fx: Fx::ZERO,
                }],
                morph_names: Vec::new(),
                default_morph_weights: Vec::new(),
            }],
            materials: vec![L3d2MaterialMeta {
                mat,
                normal_is_rg: true,
                mr_is_rg: true,
            }],
            textures,
        },
        vertex_bytes: bytemuck::cast_slice(&verts).to_vec(),
        index_bytes: bytemuck::cast_slice(&idx).to_vec(),
        morphs: Vec::new(),
        tex_bytes: texd,
        debug_edges: None,
        geometry_codec: ChunkCodec::Raw,
        tex_codec: ChunkCodec::Deflate,
    })
    .expect("encode l3d2");
    let leaked: &'static [u8] = Box::leak(blob.into_boxed_slice());
    let blobs: &'static [&'static [u8]] = Box::leak(vec![leaked].into_boxed_slice());
    Box::leak(Box::new(ModelPack { blobs }))
}

fn scene(pack: &'static ModelPack) -> DrawList3d {
    let mut list = DrawList3d::default();
    list.set_camera(Camera3d::look_at(
        wp(0.0, 0.1, 2.5),
        wp(0.0, 0.0, 0.0),
        Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: fixed::Angle::from_degrees(60),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(30),
        },
    ));
    list.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::Black),
        fog: None,
        ambient_intensity: Fx::ratio(1, 3),
        tonemap: Tonemap3d::None,
    });
    list.push(
        1,
        DrawItem3d::Light {
            kind: Light3dKind::Directional {
                direction: Vec3Fx::new(Fx::ratio(-1, 2), Fx::ratio(-1, 3), Fx::ratio(-1, 1)),
            },
            color: Color::White,
            intensity: Fx::from_int(2),
            shadows: false,
        },
    );
    list.push(
        2,
        DrawItem3d::Mesh {
            pose: Pose3d::default(),
            scale: Vec3Fx::ONE,
            mesh: Mesh3dId { pack, index: 0 },
            submesh: None,
            material_override: None,
            cast_shadows: false,
        },
    );
    list
}

fn rmse(a: &[u8], b: &[u8]) -> f32 {
    let sse: f64 = a
        .iter()
        .zip(b)
        .map(|(&x, &y)| (f64::from(x) - f64::from(y)).powi(2))
        .sum();
    (sse / a.len().max(1) as f64).sqrt() as f32
}

fn gpu_without_compression() -> Option<Gpu> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .ok()?;
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()?;
    Some(Gpu {
        instance,
        adapter,
        device,
        queue,
    })
}

#[test]
fn desktop_bc_and_mobile_etc2_render_native_and_fallback_matching_portable() {
    let Ok(mut native_cap) = Capturer::new() else {
        return;
    };
    let Some(fb_gpu) = gpu_without_compression() else {
        return;
    };
    let allowed = Features::TEXTURE_COMPRESSION_BC | Features::TEXTURE_COMPRESSION_ETC2;
    let negotiated = compressed_features_for(&fb_gpu.adapter);
    assert_eq!(negotiated & !allowed, Features::empty());
    assert_eq!(negotiated & !fb_gpu.adapter.features(), Features::empty());
    assert_eq!(fb_gpu.device.features() & allowed, Features::empty());
    let mut fb_cap = Capturer::with_gpu(fb_gpu);

    let (p_port, p_bc, p_etc) = (
        build_pack(L3d2Profile::Portable, false),
        build_pack(L3d2Profile::DesktopBc, false),
        build_pack(L3d2Profile::MobileEtc2, false),
    );
    let img_ref = native_cap
        .capture_3d(&scene(p_port), &DrawList::default(), [64, 64])
        .expect("portable");
    assert!(
        img_ref
            .pixels
            .chunks_exact(4)
            .any(|p| p[0] > 20 || p[1] > 20 || p[2] > 20)
    );
    for (name, pack) in [("DesktopBc", p_bc), ("MobileEtc2", p_etc)] {
        let img_nat = native_cap
            .capture_3d(&scene(pack), &DrawList::default(), [64, 64])
            .expect(name);
        let img_fb = fb_cap
            .capture_3d(&scene(pack), &DrawList::default(), [64, 64])
            .expect("fallback");
        let (r_nat, r_fb, r_pair) = (
            rmse(&img_ref.pixels, &img_nat.pixels),
            rmse(&img_ref.pixels, &img_fb.pixels),
            rmse(&img_nat.pixels, &img_fb.pixels),
        );
        assert!(r_nat < 8.0, "{name} native RMSE={r_nat}");
        assert!(r_fb < 8.0, "{name} fallback RMSE={r_fb}");
        assert!(r_pair < 2.0, "{name} native vs fallback RMSE={r_pair}");
        // Top-left quadrant cutout row matches sky background; opaque row below and mirrored right half stay lit.
        let bg = &img_fb.pixels[0..4];
        let top_left = &img_fb.pixels[(18 * 64 + 16) * 4..][..4];
        let opaque_left = &img_fb.pixels[(28 * 64 + 16) * 4..][..4];
        let right_mid = &img_fb.pixels[(32 * 64 + 44) * 4..][..4];
        assert!(
            top_left == bg && opaque_left[0] > 100 && right_mid[1] > 40,
            "{name} cutout/seam bg={bg:?} tl={top_left:?} ol={opaque_left:?} rm={right_mid:?}"
        );
    }
    // Non-multiple-of-4 compressed base dimensions must fall back cleanly instead of failing wgpu validation.
    for (name, prof) in [
        ("odd bc", L3d2Profile::DesktopBc),
        ("odd etc2", L3d2Profile::MobileEtc2),
    ] {
        let img_odd = native_cap
            .capture_3d(
                &scene(build_pack(prof, true)),
                &DrawList::default(),
                [64, 64],
            )
            .expect(name);
        assert!(
            img_odd
                .pixels
                .chunks_exact(4)
                .any(|p| p[0] > 20 || p[1] > 20 || p[2] > 20),
            "{name} blank"
        );
    }
}
