//! Cooking keeps what the artist authored: painted colour through simplification, texture roles and alpha cutoffs, and
//! the same bytes on every platform.

use assets3d::l3d2_meta::L3d2Meta;
use assets3d::l3d2_types::{IndexWidth, L3d2Profile, TexFormat};
use assets3d::material::DecodedTexture3d;
use assets3d::verts::L3dVertexWords;
use assets3d::{
    AuthoredForward, L3dView, MaterialAsset3d, ModelAsset3d, ModelSimData, SubmeshAsset3d,
    UvTransform3d,
};
use devtools::models3d_cook::{ModelPackOptions, cook_model_to_l3d2};
use fixed::{Aabb3, Fx, Vec3Fx};
use game::Rgba;
use game::d3::AlphaMode3d;

fn mat() -> MaterialAsset3d {
    MaterialAsset3d {
        base_color: Rgba::new(255, 255, 255, 255),
        metallic: 0,
        roughness: 255,
        emissive: Rgba::new(0, 0, 0, 255),
        emissive_strength: Fx::ONE,
        alpha_mode: AlphaMode3d::Opaque,
        double_sided: false,
        unlit: false,
        uv_transform: UvTransform3d::default(),
        base_color_tex: None,
        normal_tex: None,
        metallic_roughness_tex: None,
        occlusion_tex: None,
        emissive_tex: None,
    }
}

fn model(
    vertices: Vec<L3dVertexWords>,
    indices: Vec<u32>,
    materials: Vec<MaterialAsset3d>,
    textures: Vec<DecodedTexture3d>,
) -> ModelAsset3d {
    ModelAsset3d {
        fingerprint: [3; 32],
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
            material: None,
            skin: None,
            bone_palette: vec![],
            vertices,
            indices,
            morph_targets: vec![],
            default_morph_weights: vec![],
        }],
        materials,
        textures,
        skins: vec![],
        clips: vec![],
    }
}

fn cook(model: &ModelAsset3d, profile: L3d2Profile) -> Vec<u8> {
    let opts = ModelPackOptions {
        profile,
        ..ModelPackOptions::default()
    };
    cook_model_to_l3d2(model, &opts).unwrap()
}

const N: u32 = 32;

/// A flat grid of `N` by `N` cells whose vertices get a grey level and a texture coordinate from `paint`.
fn grid(paint: impl Fn(u32, u32) -> (u8, [f32; 2])) -> ModelAsset3d {
    let id = |x: u32, y: u32| y * (N + 1) + x;
    let (mut vs, mut ix) = (Vec::new(), Vec::new());
    for y in 0..=N {
        for x in 0..=N {
            let (c, uv) = paint(x, y);
            vs.push(L3dVertexWords {
                pos: [x as f32, y as f32, 0.0].map(f32::to_bits),
                normal: [0.0f32, 0.0, 1.0].map(f32::to_bits),
                uv0: uv.map(f32::to_bits),
                tangent: [1.0f32, 0.0, 0.0, 1.0].map(f32::to_bits),
                color_rgba8: u32::from_le_bytes([c, c, c, 255]),
                ..L3dVertexWords::default()
            });
        }
    }
    for y in 0..N {
        for x in 0..N {
            let (a, b, c, d) = (id(x, y), id(x + 1, y), id(x, y + 1), id(x + 1, y + 1));
            ix.extend([a, b, c, b, d, c]);
        }
    }
    model(vs, ix, vec![], vec![])
}

/// For each level of detail, its triangle count and the largest change it makes anywhere to the red channel (0 to 1)
/// and to the texture coordinate.
fn drift(m: &ModelAsset3d) -> Vec<(usize, f32, f32)> {
    let blob = cook(m, L3d2Profile::Portable);
    let view = L3dView::parse(&blob).unwrap();
    let meta = view.meta().unwrap();
    let (vb, ib) = (
        view.chunk_bytes(*b"VERT").unwrap(),
        view.chunk_bytes(*b"INDX").unwrap(),
    );
    let sm = &meta.submeshes[0];
    assert_eq!(sm.index_width, IndexWidth::U16);
    let at = |v: usize, o: usize| {
        let s = v * sm.vertex_format.byte_stride() + o;
        f32::from_le_bytes(vb[s..s + 4].try_into().unwrap())
    };
    let vert = |v: usize| {
        let red = f32::from(vb[v * sm.vertex_format.byte_stride() + 20]) / 255.0;
        ([at(v, 0), at(v, 4)], [red, at(v, 24), at(v, 28)])
    };
    let level = |l: &assets3d::LodRange3d| -> Vec<usize> {
        let r = l.index_offset as usize..(l.index_offset + l.index_count) as usize;
        r.map(|i| usize::from(u16::from_le_bytes([ib[i * 2], ib[i * 2 + 1]])))
            .collect()
    };
    // The attributes at every half unit of the grid.
    let sample = |ix: &[usize]| -> Vec<Option<[f32; 3]>> {
        let side = N as usize * 2;
        let mut out = vec![None; side * side];
        for t in ix.chunks_exact(3) {
            let [(a, sa), (b, sb), (c, sc)] = [vert(t[0]), vert(t[1]), vert(t[2])];
            let cross = |u: [f32; 2], v: [f32; 2], w: [f32; 2]| {
                (v[0] - u[0]) * (w[1] - u[1]) - (v[1] - u[1]) * (w[0] - u[0])
            };
            let d = cross(a, b, c);
            let span = |k: usize| {
                let (lo, hi) = (a[k].min(b[k]).min(c[k]), a[k].max(b[k]).max(c[k]));
                (lo * 2.0) as usize..((hi * 2.0) as usize).min(side)
            };
            for i in span(0) {
                for j in span(1) {
                    let p = [i as f32 * 0.5 + 0.23, j as f32 * 0.5 + 0.31];
                    let (u, v, w) = (cross(b, c, p) / d, cross(c, a, p) / d, cross(a, b, p) / d);
                    if u >= -1e-4 && v >= -1e-4 && w >= -1e-4 {
                        out[j * side + i] =
                            Some([0, 1, 2].map(|k| u * sa[k] + v * sb[k] + w * sc[k]));
                    }
                }
            }
        }
        out
    };
    let full = sample(&level(&sm.lods[0]));
    sm.lods
        .iter()
        .map(|l| {
            let (ix, mut red, mut uv) = (level(l), 0.0f32, 0.0f32);
            for (a, b) in full.iter().zip(sample(&ix)) {
                let (a, b) = (a.expect("covered"), b.expect("covered"));
                red = red.max((a[0] - b[0]).abs());
                uv = uv.max((a[1] - b[1]).abs()).max((a[2] - b[2]).abs());
            }
            (ix.len() / 3, red, uv)
        })
        .collect()
}

#[test]
fn simplified_levels_keep_painted_colours() {
    let m = grid(|x, y| (if (x / 4 + y / 4) % 2 == 0 { 255 } else { 0 }, [0.0; 2]));
    for (tris, red, _) in drift(&m) {
        assert!(red < 0.15, "{tris} triangles change red by {red}");
    }
}

#[test]
fn simplified_levels_keep_uneven_texture_mapping() {
    let bent = |v: u32| v as f32 / N as f32 + if (v / 4).is_multiple_of(2) { 0.0 } else { 0.2 };
    let m = grid(|x, y| (255, [bent(x), y as f32 / N as f32]));
    for (tris, _, uv) in drift(&m) {
        assert!(uv < 0.05, "{tris} triangles move the texture by {uv}");
    }
}

#[test]
fn even_gradients_still_simplify_fully() {
    let m = grid(|x, y| ((x * 7) as u8, [x as f32 / 8.0, y as f32 / 8.0]));
    let levels = drift(&m);
    let tris: Vec<usize> = levels.iter().map(|l| l.0).collect();
    assert_eq!(tris, [2048, 1024, 512]);
    assert!(
        levels.iter().all(|l| l.1 < 0.02 && l.2 < 0.01),
        "{levels:?}"
    );
}

#[test]
fn a_textured_sphere_still_simplifies_close_to_its_ratios() {
    let (rings, segs) = (24u32, 48u32);
    let (mut vs, mut ix) = (Vec::new(), Vec::new());
    for r in 0..=rings {
        for s in 0..=segs {
            let (u, v) = (s as f32 / segs as f32, r as f32 / rings as f32);
            let (lon, lat) = (u * std::f32::consts::TAU, v * std::f32::consts::PI);
            let (sin, cos) = (lon % std::f32::consts::TAU).sin_cos();
            let ring = if r % rings == 0 { 0.0 } else { lat.sin() };
            let p = [
                ring * cos,
                lat.cos(),
                ring * if s % segs == 0 { 0.0 } else { sin },
            ];
            vs.push(L3dVertexWords {
                pos: p.map(f32::to_bits),
                normal: p.map(f32::to_bits),
                uv0: [u, v].map(f32::to_bits),
                tangent: [1.0f32, 0.0, 0.0, 1.0].map(f32::to_bits),
                color_rgba8: 0xFFFF_FFFF,
                ..L3dVertexWords::default()
            });
        }
    }
    let id = |r: u32, s: u32| r * (segs + 1) + s;
    for r in 0..rings {
        for s in 0..segs {
            if r > 0 {
                ix.extend([id(r, s), id(r, s + 1), id(r + 1, s)]);
            }
            if r + 1 < rings {
                ix.extend([id(r, s + 1), id(r + 1, s + 1), id(r + 1, s)]);
            }
        }
    }
    let blob = cook(&model(vs, ix, vec![], vec![]), L3d2Profile::Portable);
    let meta = L3dView::parse(&blob).unwrap().meta().unwrap();
    let tris: Vec<u32> = meta.submeshes[0]
        .lods
        .iter()
        .map(|l| l.index_count / 3)
        .collect();
    assert!(
        tris.len() == 3 && tris[1] * 100 <= tris[0] * 55 && tris[2] * 100 <= tris[0] * 35,
        "{tris:?}"
    );
}

#[test]
fn a_full_set_of_2048_px_textures_packs_uncompressed() {
    let big = || DecodedTexture3d {
        width: 2048,
        height: 2048,
        rgba: vec![128; 2048 * 2048 * 4],
    };
    let mut m = mat();
    (m.base_color_tex, m.normal_tex) = (Some(0), Some(1));
    (m.metallic_roughness_tex, m.occlusion_tex) = (Some(2), Some(3));
    m.emissive_tex = Some(4);
    let meta = cook_meta(
        vec![m],
        (0..5).map(|_| big()).collect(),
        L3d2Profile::Portable,
    );
    assert_eq!(meta.textures.len(), 5);
    assert!(meta.textures.iter().all(|t| t.width == 2048));
}

fn tex(px: [u8; 4]) -> DecodedTexture3d {
    DecodedTexture3d {
        width: 4,
        height: 4,
        rgba: px.repeat(16),
    }
}

fn cook_meta(mats: Vec<MaterialAsset3d>, texs: Vec<DecodedTexture3d>, p: L3d2Profile) -> L3d2Meta {
    let v = |x: f32, y: f32| L3dVertexWords {
        pos: [x, y, 0.0].map(f32::to_bits),
        ..L3dVertexWords::default()
    };
    let m = model(
        vec![v(0.0, 0.0), v(1.0, 0.0), v(0.0, 1.0)],
        vec![0, 1, 2],
        mats,
        texs,
    );
    L3dView::parse(&cook(&m, p)).unwrap().meta().unwrap()
}

#[test]
fn an_image_used_as_colour_and_as_data_is_stored_once_for_each() {
    let mut a = mat();
    a.base_color_tex = Some(0);
    let mut b = mat();
    b.normal_tex = Some(0);
    let mut c = mat();
    (c.base_color_tex, c.occlusion_tex) = (Some(1), Some(1));
    let meta = cook_meta(
        vec![a, b, c],
        vec![tex([128, 128, 255, 255]), tex([90, 80, 70, 255])],
        L3d2Profile::Portable,
    );
    let fmts: Vec<TexFormat> = meta.textures.iter().map(|t| t.format).collect();
    assert_eq!(
        fmts,
        [
            TexFormat::Rgba8Srgb,
            TexFormat::Rgba8Srgb,
            TexFormat::Rg8,
            TexFormat::R8
        ]
    );
    let [a, b, c] = [0, 1, 2].map(|i| &meta.materials[i]);
    assert_eq!(a.mat.base_color_tex, Some(0));
    assert_eq!((b.mat.normal_tex, b.normal_is_rg), (Some(2), true));
    assert_eq!(
        (c.mat.base_color_tex, c.mat.occlusion_tex),
        (Some(1), Some(3))
    );
}

#[test]
fn cut_out_textures_keep_their_authored_alpha() {
    for (alpha, cutoff) in [(100, 64), (150, 200)] {
        for profile in [L3d2Profile::DesktopBc, L3d2Profile::MobileEtc2] {
            let mut m = mat();
            (m.base_color_tex, m.alpha_mode) = (Some(0), AlphaMode3d::Mask { cutoff });
            let v = L3dVertexWords::default();
            let blob = cook(
                &model(
                    vec![v; 3],
                    vec![0, 1, 2],
                    vec![m],
                    vec![tex([200, 40, 20, alpha])],
                ),
                profile,
            );
            let px = ModelAsset3d::decode_l3d(&blob).unwrap().textures[0]
                .rgba
                .clone();
            assert!(
                px[3].abs_diff(alpha) <= 4,
                "{profile:?} alpha {alpha} became {}",
                px[3]
            );
            assert!(
                px[0].abs_diff(200) <= 12,
                "{profile:?} colour is kept: {px:?}"
            );
        }
    }
}

#[test]
fn cooking_never_calls_the_platform_power_function() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for entry in std::fs::read_dir(src).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name.starts_with("models3d") && name.ends_with(".rs") {
            let text = std::fs::read_to_string(&path).unwrap();
            for call in [".powf(", ".powi(", ".exp(", ".ln(", ".cbrt("] {
                assert!(
                    !text.contains(call),
                    "{name} calls {call}..), whose last bit varies"
                );
            }
        }
    }
}
