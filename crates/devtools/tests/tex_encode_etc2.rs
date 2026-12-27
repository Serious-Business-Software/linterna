use assets3d::extract::ModelSimData;
use assets3d::forward::AuthoredForward;
use assets3d::l3d2::L3dView;
use assets3d::l3d2_types::{L3d2Profile, TexFormat};
use assets3d::material::{DecodedTexture3d, MaterialAsset3d, UvTransform3d};
use assets3d::model::ModelAsset3d;
use assets3d::verts::{L3dVertexWords, SubmeshAsset3d};
use devtools::models3d_cook::{ModelPackOptions, cook_model_to_l3d2};
use devtools::tex_encode::{
    encode_eac_r11, encode_eac_rg11, encode_etc2_rgb8, encode_etc2_rgb8a1, encode_etc2_rgba8,
};
use fixed::{Aabb3, Fx, Vec3Fx};
use game::{Rgba, d3::AlphaMode3d};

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
fn b8(v: f32) -> u8 {
    v.clamp(0.0, 255.0) as u8
}

fn decode_eac_u8(b: &[u8], r11: bool) -> [u8; 16] {
    let v = u64::from_be_bytes(b[..8].try_into().unwrap());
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

fn decode_etc2_rgb_block(b: &[u8], punch: bool) -> ([[u8; 4]; 16], bool) {
    let (b0, b1, b2, b3) = (b[0], b[1], b[2], b[3]);
    let (flag33, flip) = ((b3 >> 1) & 1 == 1, b3 & 1 == 1);
    let (r, dr, g, dg, bl, db) = (
        (b0 >> 3) as i32,
        s3(b0),
        (b1 >> 3) as i32,
        s3(b1),
        (b2 >> 3) as i32,
        s3(b2),
    );
    let (r_ov, g_ov, b_ov) = (
        !(0..=31).contains(&(r + dr)),
        !(0..=31).contains(&(g + dg)),
        !(0..=31).contains(&(bl + db)),
    );
    let (is_diff, is_opaque) = (punch || flag33, !punch || flag33);
    let v = u64::from_be_bytes(b[..8].try_into().unwrap());
    if is_diff && !r_ov && !g_ov && b_ov {
        let (ro, go) = (
            ext((v >> 57) & 63, 6),
            ext(((v >> 56) & 1) << 6 | ((v >> 49) & 63), 7),
        );
        let bo = ext(
            ((v >> 48) & 1) << 5 | ((v >> 43) & 3) << 3 | ((v >> 39) & 7),
            6,
        );
        let (rh, gh, bh) = (
            ext(((v >> 34) & 31) << 1 | ((v >> 32) & 1), 6),
            ext((v >> 25) & 127, 7),
            ext((v >> 19) & 63, 6),
        );
        let (rv, gv, bv) = (
            ext((v >> 13) & 63, 6),
            ext((v >> 6) & 127, 7),
            ext(v & 63, 6),
        );
        return (
            core::array::from_fn(|i| {
                let (x, y) = ((i / 4) as i32, (i % 4) as i32);
                let ch = |o, h, vt| cl8((x * (h - o) + y * (vt - o) + 4 * o + 2) >> 2);
                [ch(ro, rh, rv), ch(go, gh, gv), ch(bo, bh, bv), 255]
            }),
            true,
        );
    }
    assert!(
        !is_diff || (!r_ov && !g_ov && !b_ov),
        "unexpected T/H block"
    );
    let base = if is_diff {
        [
            [ext(r as u64, 5), ext(g as u64, 5), ext(bl as u64, 5)],
            [
                ext((r + dr) as u64, 5),
                ext((g + dg) as u64, 5),
                ext((bl + db) as u64, 5),
            ],
        ]
    } else {
        [
            [
                ext((b0 >> 4) as u64, 4),
                ext((b1 >> 4) as u64, 4),
                ext((b2 >> 4) as u64, 4),
            ],
            [
                ext((b0 & 15) as u64, 4),
                ext((b1 & 15) as u64, 4),
                ext((b2 & 15) as u64, 4),
            ],
        ]
    };
    let cw = [(b3 >> 5) as usize, ((b3 >> 2) & 7) as usize];
    let (msb, lsb) = (
        u16::from_be_bytes([b[4], b[5]]),
        u16::from_be_bytes([b[6], b[7]]),
    );
    (
        core::array::from_fn(|i| {
            let sb = usize::from(if flip { (i % 4) >= 2 } else { (i / 4) >= 2 });
            let idx = ((((msb >> i) & 1) << 1) | ((lsb >> i) & 1)) as usize;
            if !is_opaque && idx == 2 {
                return [0; 4];
            }
            let [t0, t1] = RGB_MOD[cw[sb]];
            let d = if !is_opaque {
                [0, t1, 0, -t1][idx]
            } else {
                [t0, t1, -t0, -t1][idx]
            };
            [
                cl8(base[sb][0] + d),
                cl8(base[sb][1] + d),
                cl8(base[sb][2] + d),
                255,
            ]
        }),
        false,
    )
}

fn dec_tiles<const N: usize>(
    d: &[u8],
    w: u32,
    h: u32,
    bsz: usize,
    f: impl Fn(&[u8]) -> [[u8; N]; 16],
) -> Vec<u8> {
    let (bw, bh, ws, hs) = (
        w.div_ceil(4) as usize,
        h.div_ceil(4) as usize,
        w as usize,
        h as usize,
    );
    let mut out = vec![0u8; ws * hs * N];
    for by in 0..bh {
        for bx in 0..bw {
            for (i, px) in f(&d[(by * bw + bx) * bsz..][..bsz]).iter().enumerate() {
                let (x, y) = (bx * 4 + i / 4, by * 4 + i % 4);
                if x < ws && y < hs {
                    let off = (y * ws + x) * N;
                    out[off..off + N].copy_from_slice(px);
                }
            }
        }
    }
    out
}

fn psnr(src: &[u8], dst: &[u8]) -> f64 {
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

fn fixtures(w: u32, h: u32) -> [Vec<u8>; 5] {
    let t = std::f32::consts::TAU;
    let alb = img(w, h, |x, y, u, v| {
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
    });
    let cut = img(w, h, |x, y, u, v| {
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
    });
    let sm = img(w, h, |_, _, u, v| {
        let r = ((u - 0.5).powi(2) + (v - 0.5).powi(2)).sqrt();
        [
            b8(90.0 + 130.0 * u + 20.0 * (v * 12.0).sin()),
            b8(120.0 + 100.0 * v + 18.0 * (u * 10.0).cos()),
            b8(170.0 - 90.0 * u + 50.0 * v),
            b8((1.0 - r * 2.1) * 290.0),
        ]
    });
    let nrm = img(w, h, |_, _, u, v| {
        let nx = 0.45 * (u * t * 2.0).cos() * (v * t * 2.0).sin() + 0.12 * (u * t * 5.0).sin();
        let ny = 0.45 * (u * t * 2.0).sin() * (v * t * 2.0).cos() + 0.12 * (v * t * 5.0).cos();
        let nz = (1.0 - (nx * nx + ny * ny).min(0.95)).sqrt();
        let l = (nx * nx + ny * ny + nz * nz).sqrt();
        [
            b8((nx / l * 0.5 + 0.5) * 255.0),
            b8((ny / l * 0.5 + 0.5) * 255.0),
        ]
    });
    let ao = img(w, h, |x, y, u, v| {
        let c = 180.0 + 90.0 * (u * 6.0).sin() * (v * 6.0).cos() - 60.0 * (u - 0.5).abs();
        [if (28..=31).contains(&x) && (28..=31).contains(&y) {
            0
        } else if x < 6 && y < 6 {
            255
        } else {
            b8(c)
        }]
    });
    [alb, cut, sm, nrm, ao]
}

fn dec_rgb8(d: &[u8], w: u32, h: u32) -> Vec<u8> {
    dec_tiles(d, w, h, 8, |b| decode_etc2_rgb_block(b, false).0)
}
fn dec_rgb8a1(d: &[u8], w: u32, h: u32) -> Vec<u8> {
    dec_tiles(d, w, h, 8, |b| decode_etc2_rgb_block(b, true).0)
}
fn dec_rgba8(d: &[u8], w: u32, h: u32) -> Vec<u8> {
    dec_tiles(d, w, h, 16, |b| {
        let (a, rgb) = (
            decode_eac_u8(&b[..8], false),
            decode_etc2_rgb_block(&b[8..], false).0,
        );
        core::array::from_fn(|i| [rgb[i][0], rgb[i][1], rgb[i][2], a[i]])
    })
}
fn dec_r11(d: &[u8], w: u32, h: u32) -> Vec<u8> {
    dec_tiles(d, w, h, 8, |b| decode_eac_u8(b, true).map(|v| [v]))
}
fn dec_rg11(d: &[u8], w: u32, h: u32) -> Vec<u8> {
    dec_tiles(d, w, h, 16, |b| {
        let (r, g) = (decode_eac_u8(&b[..8], true), decode_eac_u8(&b[8..], true));
        core::array::from_fn(|i| [r[i], g[i]])
    })
}

#[test]
fn etc2_encoding_is_byte_deterministic_and_handles_edge_dims() {
    let [alb, cut, sm, nrm, ao] = fixtures(64, 64);
    assert_eq!(
        encode_etc2_rgb8(&alb, 64, 64),
        encode_etc2_rgb8(&alb, 64, 64)
    );
    assert_eq!(
        encode_etc2_rgb8a1(&cut, 64, 64),
        encode_etc2_rgb8a1(&cut, 64, 64)
    );
    assert_eq!(
        encode_etc2_rgba8(&sm, 64, 64),
        encode_etc2_rgba8(&sm, 64, 64)
    );
    assert_eq!(encode_eac_r11(&ao, 64, 64), encode_eac_r11(&ao, 64, 64));
    assert_eq!(encode_eac_rg11(&nrm, 64, 64), encode_eac_rg11(&nrm, 64, 64));
    assert!(encode_etc2_rgb8(&[], 0, 0).is_empty() && encode_eac_rg11(&[], 0, 4).is_empty());
    for (w, h) in [(1u32, 1u32), (2, 2), (3, 5), (64, 64)] {
        let [alb, cut, sm, nrm, ao] = fixtures(w, h);
        let nb = w.div_ceil(4) as usize * h.div_ceil(4) as usize;
        assert_eq!(encode_etc2_rgb8(&alb, w, h).len(), nb * 8);
        assert_eq!(encode_etc2_rgb8a1(&cut, w, h).len(), nb * 8);
        assert_eq!(encode_etc2_rgba8(&sm, w, h).len(), nb * 16);
        assert_eq!(encode_eac_r11(&ao, w, h).len(), nb * 8);
        assert_eq!(encode_eac_rg11(&nrm, w, h).len(), nb * 16);
    }
}

#[test]
fn etc2_meets_psnr_floors_planar_and_column_major() {
    let [a, b, c, d, e] = fixtures(64, 64);
    let dc = dec_rgb8a1(&encode_etc2_rgb8a1(&b, 64, 64), 64, 64);
    let (pa, pb, pc, pd, pe) = (
        psnr(&a, &dec_rgb8(&encode_etc2_rgb8(&a, 64, 64), 64, 64)),
        psnr(&b, &dc),
        psnr(&c, &dec_rgba8(&encode_etc2_rgba8(&c, 64, 64), 64, 64)),
        psnr(&d, &dec_rg11(&encode_eac_rg11(&d, 64, 64), 64, 64)),
        psnr(&e, &dec_r11(&encode_eac_r11(&e, 64, 64), 64, 64)),
    );
    eprintln!("ETC2 PSNR: rgb8={pa:.2} a1={pb:.2} rgba8={pc:.2} rg11={pd:.2} r11={pe:.2}");
    assert!(
        b.chunks_exact(4)
            .zip(dc.chunks_exact(4))
            .all(|(s, t)| (s[3] >= 128) == (t[3] >= 128))
    );
    assert!(pa >= 32.0 && pb >= 32.0 && pc >= 32.0 && pd >= 36.0 && pe >= 36.0);
    let grad = img(4, 4, |x, y, _, _| {
        [
            b8(20.0 + x as f32 * 55.0),
            b8(30.0 + y as f32 * 50.0),
            b8(200.0 - x as f32 * 30.0 - y as f32 * 25.0),
            255,
        ]
    });
    let gb = encode_etc2_rgb8(&grad, 4, 4);
    let (_, used_planar) = decode_etc2_rgb_block(&gb, false);
    assert!(used_planar && psnr(&grad, &dec_rgb8(&gb, 4, 4)) >= 38.0);
    for bo_val in 0u8..64 {
        let b_base = ((bo_val << 2) | (bo_val >> 4)) as f32;
        let blk = img(4, 4, |x, y, _, _| {
            [
                b8(40.0 + x as f32 * 40.0),
                b8(40.0 + y as f32 * 40.0),
                b8(b_base),
                255,
            ]
        });
        assert!(
            psnr(&blk, &dec_rgb8(&encode_etc2_rgb8(&blk, 4, 4), 4, 4)) >= 38.0,
            "bo={bo_val}"
        );
    }
    let asym = img(4, 4, |x, y, _, _| {
        if x == 3 && y == 0 {
            [250, 250, 250, 255]
        } else {
            [15, 15, 15, 255]
        }
    });
    let ad = dec_rgb8(&encode_etc2_rgb8(&asym, 4, 4), 4, 4);
    assert!(
        ad[3 * 4] > 180 && ad[3 * 4 * 4] < 60,
        "column-major transposed: {ad:?}"
    );
    let clear = [90u8, 40, 10, 0].repeat(16);
    assert!(
        dec_rgb8a1(&encode_etc2_rgb8a1(&clear, 4, 4), 4, 4)
            .chunks_exact(4)
            .all(|p| p == [0; 4])
    );
    assert!(
        dec_r11(&encode_eac_r11(&[137u8; 16], 4, 4), 4, 4)
            .iter()
            .all(|&v| v == 137)
    );
}

#[test]
fn multi_profile_cook_emits_target_formats_caps_and_identical_sim0() {
    let glb = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../samples/art/hero_actor.glb"
    ))
    .unwrap();
    let (hero, _) = ModelAsset3d::from_glb_bytes(&glb).expect("load hero_actor.glb");
    let cook = |m: &ModelAsset3d, profile| {
        cook_model_to_l3d2(
            m,
            &ModelPackOptions {
                profile,
                ..ModelPackOptions::default()
            },
        )
        .unwrap()
    };
    let (gp, gb, ge) = (
        cook(&hero, L3d2Profile::Portable),
        cook(&hero, L3d2Profile::DesktopBc),
        cook(&hero, L3d2Profile::MobileEtc2),
    );
    let (vp, vb, ve) = (
        L3dView::parse(&gp).unwrap(),
        L3dView::parse(&gb).unwrap(),
        L3dView::parse(&ge).unwrap(),
    );
    assert_eq!(
        (vp.header().sim_sha256, vp.header().sim_fingerprint),
        (vb.header().sim_sha256, vb.header().sim_fingerprint)
    );
    assert_eq!(
        (vp.header().sim_sha256, vp.header().sim_fingerprint),
        (ve.header().sim_sha256, ve.header().sim_fingerprint)
    );
    assert_eq!(
        vp.chunk_bytes(*b"SIM0").unwrap(),
        vb.chunk_bytes(*b"SIM0").unwrap()
    );
    assert_eq!(
        vp.chunk_bytes(*b"SIM0").unwrap(),
        ve.chunk_bytes(*b"SIM0").unwrap()
    );
    let mk_mat = |alpha_mode, bc, nrm, mr, ao| MaterialAsset3d {
        base_color: Rgba::new(255, 255, 255, 255),
        metallic: 255,
        roughness: 255,
        emissive: Rgba::new(0, 0, 0, 255),
        emissive_strength: Fx::ONE,
        alpha_mode,
        double_sided: false,
        unlit: false,
        uv_transform: UvTransform3d::default(),
        base_color_tex: bc,
        normal_tex: nrm,
        metallic_roughness_tex: mr,
        occlusion_tex: ao,
        emissive_tex: None,
    };
    let tex = |w: u32, h: u32, px: [u8; 4]| DecodedTexture3d {
        width: w,
        height: h,
        rgba: px.repeat((w * h) as usize),
    };
    let v = |p: [f32; 3]| L3dVertexWords {
        pos: p.map(f32::to_bits),
        normal: [0.0f32, 0.0, 1.0].map(f32::to_bits),
        uv0: [0; 2],
        tangent: [1.0f32, 0.0, 0.0, 1.0].map(f32::to_bits),
        color_rgba8: !0,
        uv1: [0; 2],
        joints_u8x4: 0,
        weights_unorm16x4: [0, 0],
    };
    let synth = ModelAsset3d {
        fingerprint: [9u8; 32],
        sim: ModelSimData {
            authored_forward: AuthoredForward::NegZ,
            bounds: Aabb3 {
                min: Vec3Fx::ZERO,
                max: Vec3Fx::ONE,
            },
            sockets: vec![],
            equipment_sets: vec![],
            submesh_groups: vec![0],
            colliders: vec![],
        },
        submeshes: vec![SubmeshAsset3d {
            name: "s".into(),
            part_order: None,
            group: 0,
            material: Some(0),
            skin: None,
            bone_palette: vec![],
            vertices: vec![v([0.0, 0.0, 0.0]), v([1.0, 0.0, 0.0]), v([0.0, 1.0, 0.0])],
            indices: vec![0, 1, 2],
            morph_targets: vec![],
            default_morph_weights: vec![],
        }],
        materials: vec![
            mk_mat(AlphaMode3d::Opaque, Some(0), Some(1), Some(2), Some(3)),
            mk_mat(AlphaMode3d::Mask { cutoff: 128 }, Some(4), None, None, None),
            mk_mat(AlphaMode3d::Blend, Some(5), None, Some(6), Some(6)),
            mk_mat(AlphaMode3d::Opaque, Some(7), None, None, Some(7)),
        ],
        textures: vec![
            tex(2048, 4, [120, 80, 40, 255]),
            tex(8, 8, [128, 128, 255, 255]),
            tex(8, 8, [0, 160, 80, 255]),
            tex(8, 8, [200, 0, 0, 255]),
            tex(8, 8, [40, 180, 60, 255]),
            tex(8, 8, [200, 100, 50, 128]),
            tex(8, 8, [210, 140, 60, 255]),
            tex(8, 8, [90, 80, 70, 255]),
        ],
        skins: vec![],
        clips: vec![],
    };
    let (mp, mb, me) = (
        L3dView::parse(&cook(&synth, L3d2Profile::Portable))
            .unwrap()
            .meta()
            .unwrap(),
        L3dView::parse(&cook(&synth, L3d2Profile::DesktopBc))
            .unwrap()
            .meta()
            .unwrap(),
        L3dView::parse(&cook(&synth, L3d2Profile::MobileEtc2))
            .unwrap()
            .meta()
            .unwrap(),
    );
    let fmts =
        |m: &assets3d::l3d2_meta::L3d2Meta| m.textures.iter().map(|t| t.format).collect::<Vec<_>>();
    assert_eq!(
        fmts(&mp),
        vec![
            TexFormat::Rgba8Srgb,
            TexFormat::Rg8,
            TexFormat::Rg8,
            TexFormat::R8,
            TexFormat::Rgba8Srgb,
            TexFormat::Rgba8Srgb,
            TexFormat::Rgba8,
            TexFormat::Rgba8Srgb,
            TexFormat::R8
        ]
    );
    assert_eq!(
        fmts(&mb),
        vec![
            TexFormat::Bc1Srgb,
            TexFormat::Bc5,
            TexFormat::Bc5,
            TexFormat::Bc4,
            TexFormat::Bc3Srgb,
            TexFormat::Bc3Srgb,
            TexFormat::Rgba8,
            TexFormat::Bc1Srgb,
            TexFormat::Bc4
        ]
    );
    assert_eq!(
        fmts(&me),
        vec![
            TexFormat::Etc2Rgb8Srgb,
            TexFormat::EacRg11,
            TexFormat::EacRg11,
            TexFormat::EacR11,
            TexFormat::Etc2Rgba8Srgb,
            TexFormat::Etc2Rgba8Srgb,
            TexFormat::Rgba8,
            TexFormat::Etc2Rgb8Srgb,
            TexFormat::EacR11
        ]
    );
    assert_eq!(
        (
            mp.textures[0].width,
            mb.textures[0].width,
            me.textures[0].width
        ),
        (2048, 2048, 1024)
    );
    assert!(
        mb.materials[0].normal_is_rg
            && mb.materials[0].mr_is_rg
            && !mb.materials[2].mr_is_rg
            && !mb.materials[3].mr_is_rg
    );
    assert!(
        me.materials[0].normal_is_rg
            && me.materials[0].mr_is_rg
            && !me.materials[2].mr_is_rg
            && !me.materials[3].mr_is_rg
    );
}
