//! A pack that stores a texture at full size only must draw as one that stores every smaller level too.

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
use render::d3::{encode_qtangent_render, with_smaller_levels};

const SIDE: u16 = 64;

fn wp(x: f32, y: f32, z: f32) -> fixed::WorldPos3 {
    let f = |v: f32| Fx((v * 65536.0).round() as i32);
    fixed::WorldPos3::from_units(f(x), f(y), f(z))
}

/// A checkerboard of single texels, `a` and `b`, whose every smaller level is the one colour `mean`.
fn checker(
    out: &mut Vec<u8>,
    (format, mip_kind): (TexFormat, MipKind),
    [a, b, mean]: [&[u8]; 3],
    all_levels: bool,
) -> L3d2TexDesc {
    let mut mips = Vec::new();
    let mut side = SIDE;
    loop {
        out.resize(out.len().next_multiple_of(4), 0);
        let byte_offset = out.len() as u32;
        for (y, x) in (0..side).flat_map(|y| (0..side).map(move |x| (y, x))) {
            out.extend_from_slice(match (side == SIDE, (x + y) % 2) {
                (false, _) => mean,
                (true, 0) => a,
                (true, _) => b,
            });
        }
        mips.push(L3d2MipSlice {
            byte_offset,
            byte_len: out.len() as u32 - byte_offset,
            width: side,
            height: side,
        });
        if side == 1 || !all_levels {
            break;
        }
        side /= 2;
    }
    L3d2TexDesc {
        width: SIDE,
        height: SIDE,
        format,
        mip_kind,
        mips,
    }
}

/// One texture of each kind a pack holds, and their bytes.
fn textures(all_levels: bool) -> (Vec<L3d2TexDesc>, Vec<u8>) {
    let mut texd = Vec::new();
    let textures = vec![
        // Black and white average to 188 in linear light.
        checker(
            &mut texd,
            (TexFormat::Rgba8Srgb, MipKind::Color),
            [&[0, 0, 0, 255], &[255; 4], &[188, 188, 188, 255]],
            all_levels,
        ),
        // Leaning left and right averages to straight up.
        checker(
            &mut texd,
            (TexFormat::Rg8, MipKind::Normal),
            [&[218, 128], &[37, 128], &[128, 128]],
            all_levels,
        ),
        checker(
            &mut texd,
            (TexFormat::Rg8, MipKind::Linear),
            [&[100, 0], &[200, 200], &[150, 100]],
            all_levels,
        ),
        checker(
            &mut texd,
            (TexFormat::R8, MipKind::Linear),
            [&[55], &[255], &[155]],
            all_levels,
        ),
    ];
    (textures, texd)
}

fn build_pack(all_levels: bool) -> &'static ModelPack {
    let (textures, texd) = textures(all_levels);
    let q = encode_qtangent_render([0.0, 0.0, 1.0], [1.0, 0.0, 0.0, 1.0]);
    let vert = |x: f32, y: f32| L3dStaticVertex {
        pos: [x, y, 0.0].map(f32::to_bits),
        qtangent: q,
        color: [255; 4],
        uv0: [x + 0.5, 0.5 - y].map(f32::to_bits),
    };
    let verts = [
        vert(-0.5, -0.5),
        vert(0.5, -0.5),
        vert(0.5, 0.5),
        vert(-0.5, 0.5),
    ];
    let idx: Vec<u16> = vec![0, 1, 2, 0, 2, 3];
    let mat = MaterialAsset3d {
        base_color: Rgba::new(255, 255, 255, 255),
        metallic: 255,
        roughness: 255,
        emissive: Rgba::new(0, 0, 0, 255),
        emissive_strength: Fx::ZERO,
        alpha_mode: AlphaMode3d::Opaque,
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
        profile: L3d2Profile::Portable,
        render_fingerprint: [3; 32],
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

/// Needs no graphics device, so it checks the levels on a machine where the drawing test below cannot run.
#[test]
fn the_levels_made_for_a_full_size_texture_are_the_ones_a_full_pack_stores() {
    let ((full, full_bytes), (base, base_bytes)) = (textures(true), textures(false));
    for (want, desc) in full.iter().zip(&base) {
        let (made, bytes) = with_smaller_levels(desc, &base_bytes).expect("levels are made");
        assert_eq!(made.mips.len(), 7, "{:?}: 64 down to 1", desc.format);
        assert_eq!(made.mips.len(), want.mips.len());
        for (m, w) in made.mips.iter().zip(&want.mips) {
            assert_eq!((m.width, m.height), (w.width, w.height));
            let level = |s: &L3d2MipSlice, b: &[u8]| {
                b[s.byte_offset as usize..][..s.byte_len as usize].to_vec()
            };
            let (got, want) = (level(m, &bytes), level(w, &full_bytes));
            assert_eq!(got, want, "{:?} at {}", desc.format, m.width);
        }
        assert!(with_smaller_levels(want, &full_bytes).is_none());
    }
}

#[test]
fn a_texture_stored_at_full_size_only_draws_like_one_with_every_level() {
    let Ok(mut capturer) = Capturer::new() else {
        return;
    };
    // The square is about 20 pixels wide, so the renderer reads levels a quarter of the full size.
    let mut draw = |all_levels| {
        capturer
            .capture_3d(
                &scene(build_pack(all_levels)),
                &DrawList::default(),
                [64, 64],
            )
            .expect("capture")
            .pixels
    };
    let (full, base_only) = (draw(true), draw(false));
    assert!(full.chunks_exact(4).any(|p| p[0] > 40), "nothing drawn");
    let off = rmse(&full, &base_only);
    assert!(off < 1.0, "RMSE {off}");
}
