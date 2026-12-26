use assets3d::L3dView;
use assets3d::extract::ModelSimData;
use assets3d::forward::AuthoredForward;
use assets3d::l3d2_meta::{
    L3d2MaterialMeta, L3d2Meta, L3d2MipSlice, L3d2SubmeshMeta, L3d2TexDesc, LodRange3d,
};
use assets3d::l3d2_morph::{L3d2CookedInput, SparseMorphDelta, SparseMorphTarget, encode_l3d2};
use assets3d::l3d2_sim::L3dSimBundle;
use assets3d::l3d2_types::{
    ChunkCodec, IndexWidth, L3d2Profile, L3dSkinnedVertex, L3dStaticVertex, MipKind, TexFormat,
    VertexFormatId,
};
use assets3d::material::{DecodedTexture3d, MaterialAsset3d, UvTransform3d};
use assets3d::model::ModelAsset3d;
use assets3d::morph::MorphTargetAsset3d;
use assets3d::verts::{L3dVertexWords, SubmeshAsset3d};
use fixed::{Aabb3, Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    AlphaMode3d, Camera3d, DrawItem3d, DrawList3d, Environment3d, Light3dKind, Mesh3dId, ModelPack,
    Pose3d, Projection3d, Sky3d, Tonemap3d,
};
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
use render::d3::skin::blend_sparse_morphs;
use render::d3::{CapturePass3d, encode_qtangent_render, upload_l3d2_model};
use render::gpu::Gpu;
use wgpu::{IndexFormat, TextureFormat};

fn wp(x: f32, y: f32, z: f32) -> WorldPos3 {
    let f = |v: f32| Fx((v * 65536.0).round() as i32);
    WorldPos3::from_units(f(x), f(y), f(z))
}
fn srgb_to_lin(b: u8) -> f32 {
    let s = f32::from(b) / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}
fn lin_to_srgb(v: f32) -> u8 {
    let c = v.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0 + 0.5).clamp(0.0, 255.0) as u8
}
fn half_mip(src: &[u8], w: u32, h: u32, kind: MipKind) -> (u32, u32, Vec<u8>) {
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    let mut dst = Vec::with_capacity((nw * nh * 4) as usize);
    for y in 0..nh {
        for x in 0..nw {
            let blk = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| {
                let i = (((y * 2 + dy).min(h - 1) * w + (x * 2 + dx).min(w - 1)) * 4) as usize;
                [src[i], src[i + 1], src[i + 2], src[i + 3]]
            });
            let mean =
                |c: usize| ((blk.iter().map(|t| u32::from(t[c])).sum::<u32>() + 2) / 4) as u8;
            let alpha: u32 = blk.iter().map(|t| u32::from(t[3])).sum();
            let rgb = match kind {
                MipKind::Linear => [0, 1, 2].map(mean),
                MipKind::Normal => {
                    let n = [0, 1, 2]
                        .map(|c| blk.iter().map(|t| f32::from(t[c])).sum::<f32>() / 510.0 - 1.0);
                    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                    if len > 1e-5 {
                        n.map(|v| (v / len * 127.5 + 128.0).clamp(0.0, 255.0) as u8)
                    } else {
                        [128, 128, 255]
                    }
                }
                MipKind::Color | MipKind::CutOut => {
                    let wgt = kind == MipKind::CutOut && alpha > 0;
                    [0, 1, 2].map(|c| {
                        lin_to_srgb(
                            blk.iter()
                                .map(|t| {
                                    srgb_to_lin(t[c])
                                        * if wgt {
                                            f32::from(t[3]) / alpha as f32
                                        } else {
                                            0.25
                                        }
                                })
                                .sum(),
                        )
                    })
                }
            };
            dst.extend_from_slice(&[rgb[0], rgb[1], rgb[2], mean(3)]);
        }
    }
    (nw, nh, dst)
}
fn push_tex(
    rgba: &[u8],
    w: u32,
    h: u32,
    fmt: TexFormat,
    kind: MipKind,
    mr_rg: bool,
    texd: &mut Vec<u8>,
) -> L3d2TexDesc {
    let (mut cw, mut ch, mut cur, levels) = (w, h, rgba.to_vec(), w.max(h).ilog2() + 1);
    let mut mips = Vec::new();
    for lvl in 0..levels {
        while !texd.len().is_multiple_of(4) {
            texd.push(0);
        }
        let off = texd.len() as u32;
        match fmt {
            TexFormat::R8 => texd.extend(cur.chunks_exact(4).map(|p| p[0])),
            TexFormat::Rg8 if mr_rg => cur.chunks_exact(4).for_each(|p| texd.extend([p[1], p[2]])),
            TexFormat::Rg8 => cur.chunks_exact(4).for_each(|p| texd.extend([p[0], p[1]])),
            _ => texd.extend_from_slice(&cur),
        }
        mips.push(L3d2MipSlice {
            byte_offset: off,
            byte_len: texd.len() as u32 - off,
            width: cw as u16,
            height: ch as u16,
        });
        if lvl + 1 < levels {
            (cw, ch, cur) = half_mip(&cur, cw, ch, kind);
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
fn sim_data() -> ModelSimData {
    ModelSimData {
        authored_forward: AuthoredForward::NegZ,
        bounds: Aabb3::from_center_half_extents(Vec3Fx::ZERO, Vec3Fx::splat(Fx::from_int(3))),
        sockets: Vec::new(),
        equipment_sets: Vec::new(),
        submesh_groups: vec![0],
        colliders: Vec::new(),
    }
}
fn make_v(p: [f32; 3], n: [f32; 3], t: [f32; 4], uv: [f32; 2], skinned: bool) -> L3dVertexWords {
    L3dVertexWords {
        pos: p.map(f32::to_bits),
        normal: n.map(f32::to_bits),
        uv0: uv.map(f32::to_bits),
        tangent: t.map(f32::to_bits),
        color_rgba8: 0xFFFF_FFFF,
        uv1: uv.map(f32::to_bits),
        joints_u8x4: 0,
        weights_unorm16x4: if skinned { [0xFFFF, 0] } else { [0, 0] },
    }
}
fn static_pair(with_edge_chunk: bool) -> (&'static [u8], &'static [u8]) {
    let verts = vec![
        make_v(
            [-1.0, -0.8, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0, 1.0],
            [0.0, 1.0],
            false,
        ),
        make_v(
            [0.0, -0.8, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0, 1.0],
            [0.5, 1.0],
            false,
        ),
        make_v(
            [0.0, 0.8, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0, 1.0],
            [0.5, 0.0],
            false,
        ),
        make_v(
            [-1.0, 0.8, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0, 1.0],
            [0.0, 0.0],
            false,
        ),
        make_v(
            [0.0, -0.8, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0, -1.0],
            [0.5, 1.0],
            false,
        ),
        make_v(
            [1.0, -0.8, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0, -1.0],
            [1.0, 1.0],
            false,
        ),
        make_v(
            [1.0, 0.8, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0, -1.0],
            [1.0, 0.0],
            false,
        ),
        make_v(
            [0.0, 0.8, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0, -1.0],
            [0.5, 0.0],
            false,
        ),
    ];
    let indices: Vec<u32> = vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7];
    let (w, h) = (8u32, 8u32);
    let (mut bc, mut nm, mut mr, mut ao) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for y in 0..h {
        for x in 0..w {
            let cut = x == 0 && y == 0;
            bc.extend_from_slice(&[
                if x < 4 { 210 } else { 90 },
                165,
                if y < 4 { 190 } else { 100 },
                if cut { 0 } else { 255 },
            ]);
            let nx = (128.0 + 48.0 * ((x as f32 / w as f32) * std::f32::consts::TAU).sin()).round()
                as u8;
            let ny = (128.0 + 48.0 * ((y as f32 / h as f32) * std::f32::consts::TAU).cos()).round()
                as u8;
            let nz = (1.0f32
                - ((f32::from(nx) / 127.5 - 1.0).powi(2) + (f32::from(ny) / 127.5 - 1.0).powi(2)))
            .max(0.0)
            .sqrt();
            nm.extend_from_slice(&[nx, ny, (nz * 127.5 + 127.5).round() as u8, 255]);
            mr.extend_from_slice(&[0, 140, if x < 4 { 40 } else { 210 }, 255]);
            let a = if x < 4 { 128 } else { 240 };
            ao.extend_from_slice(&[a, a, a, 255]);
        }
    }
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
    let l3d1 = ModelAsset3d {
        fingerprint: [1; 32],
        sim: sim_data(),
        submeshes: vec![SubmeshAsset3d {
            name: "seam".into(),
            part_order: None,
            group: 0,
            material: Some(0),
            skin: None,
            bone_palette: Vec::new(),
            vertices: verts.clone(),
            indices: indices.clone(),
            morph_targets: Vec::new(),
            default_morph_weights: Vec::new(),
        }],
        materials: vec![mat.clone()],
        textures: [bc.clone(), nm.clone(), mr.clone(), ao.clone()]
            .into_iter()
            .map(|rgba| DecodedTexture3d {
                width: w,
                height: h,
                rgba,
            })
            .collect(),
        skins: Vec::new(),
        clips: Vec::new(),
    }
    .encode_l3d();
    let vbytes: Vec<u8> = verts
        .iter()
        .flat_map(|v| {
            bytemuck::bytes_of(&L3dStaticVertex {
                pos: v.pos,
                qtangent: encode_qtangent_render(
                    v.normal.map(f32::from_bits),
                    v.tangent.map(f32::from_bits),
                ),
                color: v.color_rgba8.to_le_bytes(),
                uv0: v.uv0,
            })
            .to_vec()
        })
        .collect();
    let ibytes: Vec<u8> = indices
        .iter()
        .flat_map(|&i| (i as u16).to_le_bytes())
        .collect();
    let mut texd = Vec::new();
    let textures = vec![
        push_tex(
            &bc,
            w,
            h,
            TexFormat::Rgba8Srgb,
            MipKind::CutOut,
            false,
            &mut texd,
        ),
        push_tex(&nm, w, h, TexFormat::Rg8, MipKind::Normal, false, &mut texd),
        push_tex(&mr, w, h, TexFormat::Rg8, MipKind::Linear, true, &mut texd),
        push_tex(&ao, w, h, TexFormat::R8, MipKind::Linear, false, &mut texd),
    ];
    let debug_edges = with_edge_chunk.then(|| {
        let e: Vec<u32> = vec![0, 1, 1, 2, 2, 3, 3, 0, 0, 2];
        let mut eb = vec![];
        [1u32, e.len() as u32]
            .into_iter()
            .chain(e)
            .for_each(|w| eb.extend_from_slice(&w.to_le_bytes()));
        eb
    });
    let l3d2 = encode_l3d2(&L3d2CookedInput {
        profile: L3d2Profile::Portable,
        render_fingerprint: [2; 32],
        sim: L3dSimBundle {
            sim_fingerprint: [1; 32],
            sim: sim_data(),
            skins: Vec::new(),
            clips: Vec::new(),
            morph_count: 0,
            default_morph_weights: Vec::new(),
        },
        meta: L3d2Meta {
            submeshes: vec![L3d2SubmeshMeta {
                name: "seam".into(),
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
                    index_count: indices.len() as u32,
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
        vertex_bytes: vbytes,
        index_bytes: ibytes,
        morphs: Vec::new(),
        tex_bytes: texd,
        debug_edges,
        geometry_codec: ChunkCodec::Raw,
        tex_codec: ChunkCodec::Deflate,
    })
    .expect("encode static l3d2");
    (
        Box::leak(l3d1.into_boxed_slice()),
        Box::leak(l3d2.into_boxed_slice()),
    )
}
fn skinned_morph_pair() -> (&'static [u8], &'static [u8]) {
    let verts = vec![
        make_v(
            [-1.0, -0.5, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0, 1.0],
            [0.0, 1.0],
            true,
        ),
        make_v(
            [0.0, -0.5, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0, 1.0],
            [0.5, 1.0],
            true,
        ),
        make_v(
            [0.0, 0.5, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0, 1.0],
            [0.5, 0.0],
            true,
        ),
        make_v(
            [-1.0, 0.5, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0, 1.0],
            [0.0, 0.0],
            true,
        ),
        make_v(
            [0.1, -0.5, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0, 1.0],
            [0.6, 1.0],
            true,
        ),
        make_v(
            [1.0, -0.5, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0, 1.0],
            [1.0, 1.0],
            true,
        ),
        make_v(
            [1.0, 0.5, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0, 1.0],
            [1.0, 0.0],
            true,
        ),
        make_v(
            [0.1, 0.5, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0, 1.0],
            [0.6, 0.0],
            true,
        ),
    ];
    let indices: Vec<u32> = vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7];
    let (dp, dn, dt) = ([0.0f32, 0.5, 0.25], [0.4f32, 0.0, -0.1], [0.0f32, 0.2, 0.0]);
    let (mut pos_d, mut nrm_d, mut tan_d) =
        (vec![[0u32; 3]; 8], vec![[0u32; 3]; 8], vec![[0u32; 3]; 8]);
    for i in [0, 1] {
        (pos_d[i], nrm_d[i], tan_d[i]) = (
            dp.map(f32::to_bits),
            dn.map(f32::to_bits),
            dt.map(f32::to_bits),
        );
    }
    let l3d1 = ModelAsset3d {
        fingerprint: [3; 32],
        sim: sim_data(),
        submeshes: vec![SubmeshAsset3d {
            name: "sk".into(),
            part_order: None,
            group: 0,
            material: None,
            skin: None,
            bone_palette: vec![1],
            vertices: verts.clone(),
            indices: indices.clone(),
            morph_targets: vec![MorphTargetAsset3d {
                name: "tilt".into(),
                pos_deltas: pos_d,
                normal_deltas: nrm_d,
                tangent_deltas: tan_d,
            }],
            default_morph_weights: vec![Fx::ZERO],
        }],
        materials: Vec::new(),
        textures: Vec::new(),
        skins: Vec::new(),
        clips: Vec::new(),
    }
    .encode_l3d();
    let vbytes: Vec<u8> = verts
        .iter()
        .flat_map(|v| {
            bytemuck::bytes_of(&L3dSkinnedVertex {
                pos: v.pos,
                qtangent: encode_qtangent_render(
                    v.normal.map(f32::from_bits),
                    v.tangent.map(f32::from_bits),
                ),
                color: v.color_rgba8.to_le_bytes(),
                uv0: v.uv0,
                joints: [0; 4],
                weights: [0xFFFF, 0, 0, 0],
            })
            .to_vec()
        })
        .collect();
    let ibytes: Vec<u8> = indices
        .iter()
        .flat_map(|&i| (i as u16).to_le_bytes())
        .collect();
    let sc = |v: [f32; 3]| {
        v.map(|c| {
            if c.abs() > 1e-5 {
                (c.abs() / 32767.0).to_bits()
            } else {
                0
            }
        })
    };
    let qt = |v: [f32; 3]| {
        v.map(|c| {
            if c.abs() > 1e-5 {
                (c.signum() * 32767.0) as i16
            } else {
                0
            }
        })
    };
    let smt = SparseMorphTarget {
        name: "tilt".into(),
        pos_scale: sc(dp),
        nrm_scale: sc(dn),
        tan_scale: sc(dt),
        entries: [0, 1]
            .into_iter()
            .map(|vertex_index| SparseMorphDelta {
                vertex_index,
                dpos: qt(dp),
                dnrm: Some(qt(dn)),
                dtan: Some(qt(dt)),
            })
            .collect(),
    };
    let l3d2 = encode_l3d2(&L3d2CookedInput {
        profile: L3d2Profile::Portable,
        render_fingerprint: [4; 32],
        sim: L3dSimBundle {
            sim_fingerprint: [3; 32],
            sim: sim_data(),
            skins: Vec::new(),
            clips: Vec::new(),
            morph_count: 1,
            default_morph_weights: vec![Fx::ZERO],
        },
        meta: L3d2Meta {
            submeshes: vec![L3d2SubmeshMeta {
                name: "sk".into(),
                part_order: None,
                group: 0,
                material: None,
                skin: None,
                bone_palette: vec![1],
                vertex_format: VertexFormatId::Skinned44,
                vertex_offset: 0,
                vertex_count: verts.len() as u32,
                index_width: IndexWidth::U16,
                index_byte_offset: 0,
                lods: vec![LodRange3d {
                    index_offset: 0,
                    index_count: indices.len() as u32,
                    max_screen_error_px: 0,
                    min_distance_fx: Fx::ZERO,
                }],
                morph_names: vec!["tilt".into()],
                default_morph_weights: vec![Fx::ZERO],
            }],
            materials: Vec::new(),
            textures: Vec::new(),
        },
        vertex_bytes: vbytes,
        index_bytes: ibytes,
        morphs: vec![vec![smt]],
        tex_bytes: Vec::new(),
        debug_edges: None,
        geometry_codec: ChunkCodec::Deflate,
        tex_codec: ChunkCodec::Raw,
    })
    .expect("encode skinned l3d2");
    (
        Box::leak(l3d1.into_boxed_slice()),
        Box::leak(l3d2.into_boxed_slice()),
    )
}
fn scene_list(mesh: Mesh3dId, skinned: bool, cam_z: f32) -> DrawList3d {
    let mut list = DrawList3d::default();
    list.set_camera(Camera3d::look_at(
        wp(0.0, 0.2, cam_z),
        wp(0.0, 0.0, 0.0),
        Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: Angle::from_degrees(60),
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
                direction: Vec3Fx::new(Fx::ratio(-1, 2), Fx::ratio(-1, 2), Fx::ratio(-1, 1)),
            },
            color: Color::White,
            intensity: Fx::from_int(2),
            shadows: false,
        },
    );
    if skinned {
        let bone = Affine3::from_trs(
            Vec3Fx::new(Fx::ZERO, Fx::ratio(1, 10), Fx::ZERO),
            QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(12)),
            Vec3Fx::ONE,
        );
        let (skin_pose, morph_weights) = (
            list.push_skin_pose(&[Affine3::IDENTITY, bone]),
            list.push_morph_weights(&[(0, Fx::ratio(4, 5))]),
        );
        list.push(
            2,
            DrawItem3d::SkinnedMesh {
                pose: Pose3d::default(),
                scale: Vec3Fx::ONE,
                mesh,
                group_mask: u64::MAX,
                skin_pose,
                morph_weights,
                material_override: None,
                cast_shadows: false,
            },
        );
    } else {
        list.push(
            2,
            DrawItem3d::Mesh {
                pose: Pose3d::default(),
                scale: Vec3Fx::ONE,
                mesh,
                submesh: None,
                material_override: None,
                cast_shadows: false,
            },
        );
    }
    list
}
fn diff_stats(a: &[u8], b: &[u8]) -> (u8, f32) {
    let (mut max_d, mut sum) = (0u8, 0u64);
    for (&x, &y) in a.iter().zip(b) {
        let d = x.abs_diff(y);
        max_d = max_d.max(d);
        sum += u64::from(d);
    }
    (max_d, sum as f32 / a.len().max(1) as f32)
}

#[test]
fn l3d2_portable_upload_parity_sparse_morphs_and_lazy_edges() {
    let Ok(mut cap) = Capturer::new() else { return };
    let ((s1, s2), (_, s2_edge), (k1, k2)) =
        (static_pair(false), static_pair(true), skinned_morph_pair());
    let mk_pack = |b: &'static [u8]| -> &'static ModelPack {
        let blobs: &'static [&'static [u8]] = Box::leak(vec![b].into_boxed_slice());
        Box::leak(Box::new(ModelPack { blobs }))
    };
    let (ps1, ps2, pse, pk1, pk2) = (
        mk_pack(s1),
        mk_pack(s2),
        mk_pack(s2_edge),
        mk_pack(k1),
        mk_pack(k2),
    );
    let (ls1, ls2) = (
        scene_list(
            Mesh3dId {
                pack: ps1,
                index: 0,
            },
            false,
            2.8,
        ),
        scene_list(
            Mesh3dId {
                pack: ps2,
                index: 0,
            },
            false,
            2.8,
        ),
    );
    let img1 = cap
        .capture_3d(&ls1, &DrawList::default(), [64, 64])
        .expect("static l3d1");
    let img2 = cap
        .capture_3d(&ls2, &DrawList::default(), [64, 64])
        .expect("static l3d2");
    assert!(
        img2.pixels
            .chunks_exact(4)
            .any(|p| p[0] > 20 || p[1] > 20 || p[2] > 20)
    );
    let (s_max, s_mean) = diff_stats(&img1.pixels, &img2.pixels);
    assert!(
        s_max <= 3 && s_mean < 0.5,
        "static diff max={s_max} mean={s_mean}"
    );
    let d1 = cap
        .capture_3d(
            &scene_list(
                Mesh3dId {
                    pack: ps1,
                    index: 0,
                },
                false,
                12.0,
            ),
            &DrawList::default(),
            [64, 64],
        )
        .expect("distant l3d1");
    let d2 = cap
        .capture_3d(
            &scene_list(
                Mesh3dId {
                    pack: ps2,
                    index: 0,
                },
                false,
                12.0,
            ),
            &DrawList::default(),
            [64, 64],
        )
        .expect("distant l3d2");
    assert!(
        d2.pixels
            .chunks_exact(4)
            .any(|p| p[0] > 20 || p[1] > 20 || p[2] > 20)
    );
    let (d_max, d_mean) = diff_stats(&d1.pixels, &d2.pixels);
    assert!(
        d_max <= 3 && d_mean < 0.5,
        "distant mip diff max={d_max} mean={d_mean}"
    );
    {
        let sm = &cap
            .composer()
            .d3()
            .cached_model(Mesh3dId {
                pack: ps2,
                index: 0,
            })
            .expect("cached s2")
            .submeshes[0];
        assert!(sm.morph_base.is_none() && sm.edge_buffer.is_none() && sm.edge_count == 0);
        assert_eq!(sm.index_format, IndexFormat::Uint16);
    }
    let wire = cap
        .capture_pass_3d(
            &ls2,
            &DrawList::default(),
            [64, 64],
            CapturePass3d::Wireframe,
        )
        .expect("wireframe");
    assert!(wire.pixels.chunks_exact(4).any(|p| p[0] > 200));
    let sm = &cap
        .composer()
        .d3()
        .cached_model(Mesh3dId {
            pack: ps2,
            index: 0,
        })
        .expect("cached s2")
        .submeshes[0];
    assert!(
        sm.edge_buffer.is_some() && sm.edge_count == 20,
        "edge_count={}",
        sm.edge_count
    );
    let wire_e = cap
        .capture_pass_3d(
            &scene_list(
                Mesh3dId {
                    pack: pse,
                    index: 0,
                },
                false,
                2.8,
            ),
            &DrawList::default(),
            [64, 64],
            CapturePass3d::Wireframe,
        )
        .expect("wireframe edge chunk");
    assert!(wire_e.pixels.chunks_exact(4).any(|p| p[0] > 200));
    assert_eq!(
        cap.composer()
            .d3()
            .cached_model(Mesh3dId {
                pack: pse,
                index: 0
            })
            .expect("cached se")
            .submeshes[0]
            .edge_count,
        10
    );

    let (lk1, lk2) = (
        scene_list(
            Mesh3dId {
                pack: pk1,
                index: 0,
            },
            true,
            2.8,
        ),
        scene_list(
            Mesh3dId {
                pack: pk2,
                index: 0,
            },
            true,
            2.8,
        ),
    );
    let sk1 = cap
        .capture_3d(&lk1, &DrawList::default(), [64, 64])
        .expect("skinned l3d1");
    let sk2 = cap
        .capture_3d(&lk2, &DrawList::default(), [64, 64])
        .expect("skinned l3d2");
    assert!(
        sk2.pixels
            .chunks_exact(4)
            .any(|p| p[0] > 20 || p[1] > 20 || p[2] > 20),
        "skinned l3d2 frame is blank"
    );
    let (k_max, k_mean) = diff_stats(&sk1.pixels, &sk2.pixels);
    assert!(
        k_max <= 3 && k_mean < 0.5,
        "skinned diff max={k_max} mean={k_mean}"
    );
    let smk = &cap
        .composer()
        .d3()
        .cached_model(Mesh3dId {
            pack: pk2,
            index: 0,
        })
        .expect("cached k2")
        .submeshes[0];
    let base = smk
        .morph_base
        .as_ref()
        .expect("morphed submesh keeps morph_base");
    let stride = smk.vertex_format.byte_stride();
    let blended = blend_sparse_morphs(base, stride, &smk.morph_targets, &[(0, 0.8)]);
    assert_eq!(
        &blended[2 * stride..8 * stride],
        &base.base_bytes[2 * stride..8 * stride]
    );
    assert_ne!(&blended[0..20], &base.base_bytes[0..20]);
    let zero_scale_mt = SparseMorphTarget {
        name: "zs".into(),
        pos_scale: [0; 3],
        nrm_scale: [0; 3],
        tan_scale: [0; 3],
        entries: vec![SparseMorphDelta {
            vertex_index: 0,
            dpos: [0; 3],
            dnrm: Some([100, 0, 0]),
            dtan: None,
        }],
    };
    assert_eq!(
        blend_sparse_morphs(base, stride, &[zero_scale_mt], &[(0, 1.0)]),
        base.base_bytes
    );

    let Ok(gpu) = Gpu::new_headless() else { return };
    let pipes = render::d3::ModelPipelines::new(
        &render::d3::Renderer3d::new(&gpu, TextureFormat::Rgba8UnormSrgb),
        &gpu,
    );
    let bad_l3d2 = encode_l3d2(&L3d2CookedInput {
        profile: L3d2Profile::DesktopBc,
        render_fingerprint: [9; 32],
        sim: L3dSimBundle {
            sim_fingerprint: [9; 32],
            sim: sim_data(),
            skins: Vec::new(),
            clips: Vec::new(),
            morph_count: 0,
            default_morph_weights: Vec::new(),
        },
        meta: L3d2Meta {
            submeshes: Vec::new(),
            materials: Vec::new(),
            textures: vec![L3d2TexDesc {
                width: 4,
                height: 4,
                format: TexFormat::Bc1Srgb,
                mip_kind: MipKind::Color,
                mips: vec![L3d2MipSlice {
                    byte_offset: 0,
                    byte_len: 7,
                    width: 4,
                    height: 4,
                }],
            }],
        },
        vertex_bytes: Vec::new(),
        index_bytes: Vec::new(),
        morphs: Vec::new(),
        tex_bytes: vec![0u8; 7],
        debug_edges: None,
        geometry_codec: ChunkCodec::Raw,
        tex_codec: ChunkCodec::Raw,
    })
    .expect("bc1 blob");
    assert!(
        upload_l3d2_model(&gpu, &pipes, &L3dView::parse(&bad_l3d2).expect("parse bc1")).is_none()
    );
}

fn rigid_morphed_l3d2() -> &'static [u8] {
    let verts = [
        make_v(
            [-0.5, -0.5, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0, 1.0],
            [0.0, 1.0],
            false,
        ),
        make_v(
            [0.5, -0.5, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0, 1.0],
            [1.0, 1.0],
            false,
        ),
        make_v(
            [0.0, 0.2, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0, 1.0],
            [0.5, 0.0],
            false,
        ),
    ];
    let indices: [u32; 3] = [0, 1, 2];
    let vbytes: Vec<u8> = verts
        .iter()
        .flat_map(|v| {
            bytemuck::bytes_of(&L3dSkinnedVertex {
                pos: v.pos,
                qtangent: encode_qtangent_render(
                    v.normal.map(f32::from_bits),
                    v.tangent.map(f32::from_bits),
                ),
                color: v.color_rgba8.to_le_bytes(),
                uv0: v.uv0,
                joints: [0; 4],
                weights: [0; 4],
            })
            .to_vec()
        })
        .collect();
    let ibytes: Vec<u8> = indices
        .iter()
        .flat_map(|&i| (i as u16).to_le_bytes())
        .collect();
    let smt = SparseMorphTarget {
        name: "lift_peak".into(),
        pos_scale: [0, (0.9f32 / 32767.0).to_bits(), 0],
        nrm_scale: [0; 3],
        tan_scale: [0; 3],
        entries: vec![SparseMorphDelta {
            vertex_index: 2,
            dpos: [0, 32767, 0],
            dnrm: None,
            dtan: None,
        }],
    };
    let l3d2 = encode_l3d2(&L3d2CookedInput {
        profile: L3d2Profile::Portable,
        render_fingerprint: [11; 32],
        sim: L3dSimBundle {
            sim_fingerprint: [10; 32],
            sim: sim_data(),
            skins: Vec::new(),
            clips: Vec::new(),
            morph_count: 1,
            default_morph_weights: vec![Fx::ZERO],
        },
        meta: L3d2Meta {
            submeshes: vec![L3d2SubmeshMeta {
                name: "rigid_morph".into(),
                part_order: None,
                group: 0,
                material: None,
                skin: None,
                bone_palette: Vec::new(),
                vertex_format: VertexFormatId::Skinned44,
                vertex_offset: 0,
                vertex_count: verts.len() as u32,
                index_width: IndexWidth::U16,
                index_byte_offset: 0,
                lods: vec![LodRange3d {
                    index_offset: 0,
                    index_count: indices.len() as u32,
                    max_screen_error_px: 0,
                    min_distance_fx: Fx::ZERO,
                }],
                morph_names: vec!["lift_peak".into()],
                default_morph_weights: vec![Fx::ZERO],
            }],
            materials: Vec::new(),
            textures: Vec::new(),
        },
        vertex_bytes: vbytes,
        index_bytes: ibytes,
        morphs: vec![vec![smt]],
        tex_bytes: Vec::new(),
        debug_edges: None,
        geometry_codec: ChunkCodec::Raw,
        tex_codec: ChunkCodec::Raw,
    })
    .expect("encode rigid morphed l3d2");
    Box::leak(l3d2.into_boxed_slice())
}

#[test]
fn l3d2_unskinned_morphed_submesh_deforms_via_skinned_draw() {
    let Ok(mut cap) = Capturer::new() else { return };
    let blob = rigid_morphed_l3d2();
    let blobs: &'static [&'static [u8]] = Box::leak(vec![blob].into_boxed_slice());
    let pack: &'static ModelPack = Box::leak(Box::new(ModelPack { blobs }));
    let mesh = Mesh3dId { pack, index: 0 };
    let draw_with_weight = |w: Fx| {
        let mut list = DrawList3d::default();
        list.set_camera(Camera3d::look_at(
            wp(0.0, 0.2, 2.8),
            wp(0.0, 0.2, 0.0),
            Vec3Fx::Y,
            Projection3d::Perspective {
                fov_y: Angle::from_degrees(60),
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
                    direction: Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::ratio(-1, 1)),
                },
                color: Color::White,
                intensity: Fx::from_int(2),
                shadows: false,
            },
        );
        let skin_pose = list.push_skin_pose(&[Affine3::from_trs(
            Vec3Fx::new(Fx::from_int(5), Fx::ZERO, Fx::ZERO),
            QuatFx::IDENTITY,
            Vec3Fx::ONE,
        )]);
        let morph_weights = list.push_morph_weights(&[(0, w)]);
        list.push(
            2,
            DrawItem3d::SkinnedMesh {
                pose: Pose3d::default(),
                scale: Vec3Fx::ONE,
                mesh,
                group_mask: u64::MAX,
                skin_pose,
                morph_weights,
                material_override: None,
                cast_shadows: false,
            },
        );
        list
    };
    let rest = cap
        .capture_3d(&draw_with_weight(Fx::ZERO), &DrawList::default(), [64, 64])
        .expect("rest");
    let bent = cap
        .capture_3d(&draw_with_weight(Fx::ONE), &DrawList::default(), [64, 64])
        .expect("morphed");
    assert!(
        rest.pixels
            .chunks_exact(4)
            .any(|p| p[0] > 20 || p[1] > 20 || p[2] > 20),
        "zero-weight unskinned morph was moved offscreen by bone pose"
    );
    let (max_d, mean_d) = diff_stats(&rest.pixels, &bent.pixels);
    assert!(
        max_d > 80 && mean_d > 1.0,
        "expected visible morph deformation, got max={max_d} mean={mean_d}"
    );
    let sm = &cap
        .composer()
        .d3()
        .cached_model(mesh)
        .expect("cached")
        .submeshes[0];
    assert_eq!(sm.vertex_format, VertexFormatId::Skinned44);
    assert!(sm.morph_base.is_some());
}

#[test]
fn blend_sparse_morphs_sanitizes_non_finite_scales() {
    let v = make_v(
        [0.25, -0.5, 0.75],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 0.0, 1.0],
        [0.0, 0.0],
        false,
    );
    let base_bytes = bytemuck::bytes_of(&L3dSkinnedVertex {
        pos: v.pos,
        qtangent: encode_qtangent_render(
            v.normal.map(f32::from_bits),
            v.tangent.map(f32::from_bits),
        ),
        color: v.color_rgba8.to_le_bytes(),
        uv0: v.uv0,
        joints: [0; 4],
        weights: [0; 4],
    })
    .to_vec();
    let base = render::d3::models::MorphBaseVertices {
        pos: vec![v.pos.map(f32::from_bits)],
        normal: vec![v.normal.map(f32::from_bits)],
        tangent: vec![v.tangent.map(f32::from_bits)],
        base_bytes: base_bytes.clone(),
    };
    let bad_mt = SparseMorphTarget {
        name: "bad".into(),
        pos_scale: [
            f32::NAN.to_bits(),
            f32::INFINITY.to_bits(),
            f32::NEG_INFINITY.to_bits(),
        ],
        nrm_scale: [
            f32::INFINITY.to_bits(),
            f32::NAN.to_bits(),
            f32::NEG_INFINITY.to_bits(),
        ],
        tan_scale: [
            f32::NEG_INFINITY.to_bits(),
            f32::INFINITY.to_bits(),
            f32::NAN.to_bits(),
        ],
        entries: vec![SparseMorphDelta {
            vertex_index: 0,
            dpos: [1000, -2000, 3000],
            dnrm: Some([500, -500, 500]),
            dtan: Some([-500, 500, -500]),
        }],
    };
    let out = blend_sparse_morphs(
        &base,
        VertexFormatId::Skinned44.byte_stride(),
        &[bad_mt],
        &[(0, 1.0)],
    );
    assert_eq!(out, base_bytes);
    for off in [0usize, 4, 8] {
        let f = f32::from_le_bytes(out[off..off + 4].try_into().expect("4B float"));
        assert!(f.is_finite(), "non-finite position float at {off}: {f}");
    }
    let mixed_mt = SparseMorphTarget {
        name: "mixed".into(),
        pos_scale: [
            f32::NAN.to_bits(),
            0.001f32.to_bits(),
            f32::INFINITY.to_bits(),
        ],
        nrm_scale: [
            f32::NAN.to_bits(),
            0.001f32.to_bits(),
            f32::INFINITY.to_bits(),
        ],
        tan_scale: [
            f32::INFINITY.to_bits(),
            f32::NAN.to_bits(),
            0.001f32.to_bits(),
        ],
        entries: vec![SparseMorphDelta {
            vertex_index: 0,
            dpos: [1000, 250, -1000],
            dnrm: Some([500, 100, -500]),
            dtan: Some([500, -500, 100]),
        }],
    };
    let mixed_out = blend_sparse_morphs(
        &base,
        VertexFormatId::Skinned44.byte_stride(),
        &[mixed_mt],
        &[(0, 1.0)],
    );
    let px = f32::from_le_bytes(mixed_out[0..4].try_into().expect("px"));
    let py = f32::from_le_bytes(mixed_out[4..8].try_into().expect("py"));
    let pz = f32::from_le_bytes(mixed_out[8..12].try_into().expect("pz"));
    assert_eq!(px, 0.25);
    assert!((py - -0.25).abs() < 1e-5, "py={py}");
    assert_eq!(pz, 0.75);
}
