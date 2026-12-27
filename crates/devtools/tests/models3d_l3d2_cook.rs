use assets3d::animation::{
    JointAsset3d, RawClipAsset3d, RawEvent3d, RawInterp3d, RawTrack3d, RawTrackKind3d,
    SkinBindAsset3d,
};
use assets3d::extract::{ModelSimData, Socket3d};
use assets3d::forward::AuthoredForward;
use assets3d::l3d2::L3dView;
use assets3d::l3d2_sim::{L3dSimBundle, encode_sim0};
use assets3d::l3d2_types::{L3d2Profile, MipKind, TexFormat};
use assets3d::material::{DecodedTexture3d, MaterialAsset3d, UvTransform3d};
use assets3d::model::ModelAsset3d;
use assets3d::verts::{L3dVertexWords, SubmeshAsset3d};
use devtools::models3d_cook::{ModelPackOptions, cook_model_to_l3d2};
use devtools::models3d_pack::{DetailedModelSpec, LodSpec};
use devtools::models3d_tex::cook_textures_portable;
use fixed::{Aabb3, Affine3, Angle, Fx, QuatFx, Vec3Fx};
use game::Rgba;
use game::d3::AlphaMode3d;

fn blank_mat() -> MaterialAsset3d {
    MaterialAsset3d {
        base_color: Rgba::new(255, 255, 255, 255),
        metallic: 255,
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

fn solid_tex(w: u32, h: u32, px: [u8; 4]) -> DecodedTexture3d {
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for _ in 0..(w * h) {
        rgba.extend_from_slice(&px);
    }
    DecodedTexture3d {
        width: w,
        height: h,
        rgba,
    }
}

fn tri_submesh(material: Option<u16>, skin: Option<u16>, palette: Vec<u16>) -> SubmeshAsset3d {
    let vert = |pos: [f32; 3], uv: [f32; 2]| L3dVertexWords {
        pos: pos.map(f32::to_bits),
        normal: [0.0f32, 0.0, 1.0].map(f32::to_bits),
        uv0: uv.map(f32::to_bits),
        tangent: [1.0f32, 0.0, 0.0, 1.0].map(f32::to_bits),
        color_rgba8: 0xFFFF_FFFF,
        uv1: [0; 2],
        joints_u8x4: 0,
        weights_unorm16x4: if skin.is_some() { [0xFFFF, 0] } else { [0, 0] },
    };
    SubmeshAsset3d {
        name: "mesh".to_owned(),
        part_order: None,
        group: 0,
        material,
        skin,
        bone_palette: palette,
        vertices: vec![
            vert([0.0, 0.0, 0.0], [0.0, 0.0]),
            vert([1.0, 0.0, 0.0], [1.0, 0.0]),
            vert([0.0, 1.0, 0.0], [0.0, 1.0]),
        ],
        indices: vec![0, 1, 2],
        morph_targets: Vec::new(),
        default_morph_weights: Vec::new(),
    }
}

fn empty_sim() -> ModelSimData {
    ModelSimData {
        authored_forward: AuthoredForward::NegZ,
        bounds: Aabb3 {
            min: Vec3Fx::ZERO,
            max: Vec3Fx::ONE,
        },
        sockets: Vec::new(),
        equipment_sets: Vec::new(),
        submesh_groups: vec![0],
        colliders: Vec::new(),
    }
}

fn base_model(materials: Vec<MaterialAsset3d>, textures: Vec<DecodedTexture3d>) -> ModelAsset3d {
    ModelAsset3d {
        fingerprint: [7u8; 32],
        sim: empty_sim(),
        submeshes: vec![tri_submesh(Some(0), None, Vec::new())],
        materials,
        textures,
        skins: Vec::new(),
        clips: Vec::new(),
    }
}

fn sample_s(times: &[u64], t: u64) -> (usize, usize, Fx) {
    let last = times.len() - 1;
    if t <= times[0] {
        return (0, 0, Fx::ZERO);
    }
    if t >= times[last] {
        return (last, last, Fx::ZERO);
    }
    let i = times.partition_point(|&tk| tk <= t) - 1;
    let dt = times[i + 1] - times[i];
    if dt == 0 {
        return (i, i, Fx::ZERO);
    }
    let s = Fx(
        (((u128::from(t - times[i]) << 16) + u128::from(dt / 2)) / u128::from(dt)).min(65_536)
            as i32,
    );
    (i, i + 1, s)
}

fn eval_vec3_track(tr: &RawTrack3d, t: u64) -> Vec3Fx {
    let (RawTrackKind3d::Translation(v) | RawTrackKind3d::Scale(v)) = &tr.values else {
        panic!("expected vec3 track");
    };
    let (i0, i1, s) = sample_s(&tr.times_us, t);
    v[i0].add_sat(v[i1].sub_sat(v[i0]).scale_sat(s))
}

fn eval_quat_track(tr: &RawTrack3d, t: u64) -> QuatFx {
    let RawTrackKind3d::Rotation(v) = &tr.values else {
        panic!("expected quat track");
    };
    let (i0, i1, s) = sample_s(&tr.times_us, t);
    v[i0].slerp(v[i1], s)
}

fn eval_weight_track(tr: &RawTrack3d, t: u64, target: usize) -> Fx {
    let RawTrackKind3d::Weights { targets, values } = &tr.values else {
        panic!("expected weights track");
    };
    let tc = usize::from(*targets);
    let (i0, i1, s) = sample_s(&tr.times_us, t);
    let (a, b) = (values[i0 * tc + target], values[i1 * tc + target]);
    a.add_sat(b.sub_sat(a).mul_sat(s))
}

#[test]
fn separate_roles_cook_to_specialized_formats_with_full_mip_chains() {
    let mut bc_rgba = Vec::with_capacity(8 * 8 * 4);
    let mut nm_rgba = Vec::with_capacity(8 * 8 * 4);
    for y in 0..8 {
        for x in 0..8 {
            if (x + y) % 2 == 0 {
                bc_rgba.extend_from_slice(&[255, 0, 0, 255]);
                nm_rgba.extend_from_slice(&[255, 128, 128, 255]);
            } else {
                bc_rgba.extend_from_slice(&[0, 255, 0, 0]);
                nm_rgba.extend_from_slice(&[128, 128, 255, 255]);
            }
        }
    }
    let mut mat = blank_mat();
    mat.alpha_mode = AlphaMode3d::Mask { cutoff: 128 };
    mat.base_color_tex = Some(0);
    mat.normal_tex = Some(1);
    mat.occlusion_tex = Some(2);
    mat.metallic_roughness_tex = Some(3);
    let model = base_model(
        vec![mat],
        vec![
            DecodedTexture3d {
                width: 8,
                height: 8,
                rgba: bc_rgba,
            },
            DecodedTexture3d {
                width: 8,
                height: 8,
                rgba: nm_rgba,
            },
            solid_tex(8, 8, [200, 50, 25, 255]),
            solid_tex(8, 8, [10, 180, 90, 255]),
        ],
    );

    let (mats, descs, texd) = cook_textures_portable(&model, 2048);
    assert!(mats[0].normal_is_rg);
    assert!(mats[0].mr_is_rg);
    assert_eq!(descs.len(), 4);
    for d in &descs {
        assert_eq!(d.mips.len(), 4);
        for m in &d.mips {
            assert_eq!(m.byte_offset % 4, 0);
        }
    }

    assert_eq!(descs[0].format, TexFormat::Rgba8Srgb);
    assert_eq!(descs[0].mip_kind, MipKind::CutOut);
    let bc_m1 = descs[0].mips[1];
    let px = &texd[bc_m1.byte_offset as usize..bc_m1.byte_offset as usize + 4];
    assert_eq!(px, &[255, 0, 0, 128]);

    assert_eq!(descs[1].format, TexFormat::Rg8);
    assert_eq!(descs[1].mip_kind, MipKind::Normal);
    assert_eq!(descs[1].mips[0].byte_len, 8 * 8 * 2);
    let nm_m1 = descs[1].mips[1];
    let nxy = &texd[nm_m1.byte_offset as usize..nm_m1.byte_offset as usize + 2];
    assert!((i16::from(nxy[0]) - 218).abs() <= 2, "got nxy={nxy:?}");
    assert!((i16::from(nxy[1]) - 128).abs() <= 1, "got nxy={nxy:?}");

    assert_eq!(descs[2].format, TexFormat::R8);
    assert_eq!(descs[2].mip_kind, MipKind::Linear);
    assert_eq!(descs[2].mips[0].byte_len, 8 * 8);
    let ao_m0 = descs[2].mips[0];
    assert!(
        texd[ao_m0.byte_offset as usize..(ao_m0.byte_offset + ao_m0.byte_len) as usize]
            .iter()
            .all(|&b| b == 200)
    );

    assert_eq!(descs[3].format, TexFormat::Rg8);
    assert_eq!(descs[3].mip_kind, MipKind::Linear);
    assert_eq!(descs[3].mips[0].byte_len, 8 * 8 * 2);
    let mr_m0 = descs[3].mips[0];
    let mr_slice = &texd[mr_m0.byte_offset as usize..(mr_m0.byte_offset + mr_m0.byte_len) as usize];
    assert!(mr_slice.chunks_exact(2).all(|p| p == [180, 90]));
}

#[test]
fn shared_orm_stays_one_texture_and_colour_with_data_becomes_two() {
    let mut orm = blank_mat();
    orm.occlusion_tex = Some(0);
    orm.metallic_roughness_tex = Some(0);
    let model = base_model(vec![orm], vec![solid_tex(4, 4, [210, 140, 60, 255])]);
    let (mats, descs, texd) = cook_textures_portable(&model, 2048);
    assert_eq!(descs.len(), 1);
    assert_eq!(descs[0].format, TexFormat::Rgba8);
    assert_eq!(descs[0].mip_kind, MipKind::Linear);
    assert!(!mats[0].mr_is_rg);
    assert!(!mats[0].normal_is_rg);
    let m0 = descs[0].mips[0];
    assert_eq!(
        &texd[m0.byte_offset as usize..m0.byte_offset as usize + 4],
        &[210, 140, 60, 255]
    );

    let mut mixed = blank_mat();
    mixed.base_color_tex = Some(0);
    mixed.occlusion_tex = Some(0);
    let mixed_model = base_model(vec![mixed], vec![solid_tex(4, 4, [90, 80, 70, 255])]);
    let (mm, md, _) = cook_textures_portable(&mixed_model, 2048);
    assert_eq!(md.len(), 2);
    assert_eq!(md[0].format, TexFormat::Rgba8Srgb);
    assert_eq!(md[1].format, TexFormat::R8);
    assert_eq!(mm[0].mat.base_color_tex, Some(0));
    assert_eq!(mm[0].mat.occlusion_tex, Some(1));
    assert!(!mm[0].mr_is_rg);
    assert!(!mm[0].normal_is_rg);
}

#[test]
fn max_texture_size_caps_offline_without_changing_sim0_or_sim_fingerprint() {
    let mut mat = blank_mat();
    mat.base_color_tex = Some(0);
    let model = base_model(vec![mat], vec![solid_tex(128, 128, [120, 180, 240, 255])]);

    let full = cook_model_to_l3d2(
        &model,
        &ModelPackOptions {
            profile: L3d2Profile::Portable,
            max_texture_size: Some(2048),
            lod_ratios: None,
            keep_edges: false,
        },
    )
    .expect("cook full");
    let capped = cook_model_to_l3d2(
        &model,
        &ModelPackOptions {
            profile: L3d2Profile::MobileEtc2,
            max_texture_size: Some(64),
            lod_ratios: None,
            keep_edges: false,
        },
    )
    .expect("cook capped");

    let vf = L3dView::parse(&full).expect("parse full");
    let vc = L3dView::parse(&capped).expect("parse capped");
    let mc = vc.meta().expect("meta capped");
    assert_eq!((mc.textures[0].width, mc.textures[0].height), (64, 64));
    assert_eq!(mc.textures[0].mips.len(), 7);
    assert_eq!(vf.header().sim_sha256, vc.header().sim_sha256);
    assert_eq!(vf.header().sim_fingerprint, vc.header().sim_fingerprint);
    assert_eq!(
        vf.chunk_bytes(*b"SIM0").unwrap(),
        vc.chunk_bytes(*b"SIM0").unwrap()
    );
    assert_ne!(
        vf.header().render_fingerprint,
        vc.header().render_fingerprint
    );
}

#[test]
fn toposort_skin_and_prune_linear_keyframes_preserve_pose_and_shrink_sim0() {
    let joint = |name: &str, parent: Option<u16>| JointAsset3d {
        name: name.to_owned(),
        parent,
        rest_pos: Vec3Fx::ZERO,
        rest_rot: QuatFx::IDENTITY,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    };
    let skin = SkinBindAsset3d {
        name: "rig".to_owned(),
        joints: vec![
            joint("child", Some(1)),
            joint("root", None),
            joint("leaf", Some(0)),
        ],
        root_transform: Affine3::IDENTITY,
    };
    let q_end =
        QuatFx::from_axis_angle(Vec3Fx::new(Fx::ZERO, Fx::ONE, Fx::ZERO), Angle(0x2000_0000));
    let q_mid = QuatFx::IDENTITY.slerp(q_end, Fx::from_int(1).div_sat(Fx::from_int(2)));
    let clip = RawClipAsset3d {
        name: "walk".to_owned(),
        duration_us: 1_000_000,
        tracks: vec![
            RawTrack3d {
                joint: 0,
                interp: RawInterp3d::Linear,
                times_us: vec![0, 250_000, 500_000, 750_000, 1_000_000],
                values: RawTrackKind3d::Translation(vec![
                    Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::ZERO),
                    Vec3Fx::new(Fx(16_384), Fx::ZERO, Fx::ZERO),
                    Vec3Fx::new(Fx(32_768), Fx::ZERO, Fx::ZERO),
                    Vec3Fx::new(Fx(49_152), Fx::ZERO, Fx::ZERO),
                    Vec3Fx::new(Fx(65_536), Fx::ZERO, Fx::ZERO),
                ]),
                tangents: None,
            },
            RawTrack3d {
                joint: 2,
                interp: RawInterp3d::Linear,
                times_us: vec![0, 500_000, 1_000_000],
                values: RawTrackKind3d::Rotation(vec![QuatFx::IDENTITY, q_mid, q_end]),
                tangents: None,
            },
            RawTrack3d {
                joint: 0,
                interp: RawInterp3d::Linear,
                times_us: vec![0, 500_000, 500_000, 1_000_000],
                values: RawTrackKind3d::Weights {
                    targets: 1,
                    values: vec![Fx::ZERO, Fx::ZERO, Fx::ONE, Fx::ONE],
                },
                tangents: None,
            },
        ],
        events: vec![RawEvent3d {
            time_us: 500_000,
            name: "step".to_owned(),
        }],
    };
    let mut sim = empty_sim();
    sim.sockets.push(Socket3d {
        name: "hand".to_owned(),
        bone: Some(0),
        local_pos: Vec3Fx::ZERO,
        local_rot: QuatFx::IDENTITY,
    });
    let model = ModelAsset3d {
        fingerprint: [3u8; 32],
        sim,
        submeshes: vec![tri_submesh(None, Some(0), vec![0, 1, 2])],
        materials: Vec::new(),
        textures: Vec::new(),
        skins: vec![skin.clone()],
        clips: vec![clip.clone()],
    };
    let unpruned_len = encode_sim0(&L3dSimBundle {
        sim_fingerprint: [0u8; 32],
        sim: model.sim.clone(),
        skins: model.skins.clone(),
        clips: model.clips.clone(),
        morph_count: 0,
        default_morph_weights: Vec::new(),
    })
    .len();

    let l3d = cook_model_to_l3d2(&model, &ModelPackOptions::default()).expect("cook");
    let view = L3dView::parse(&l3d).expect("parse");
    let sim0_len = view.chunk_bytes(*b"SIM0").unwrap().len();
    assert!(
        sim0_len < unpruned_len,
        "sim0={sim0_len} unpruned={unpruned_len}"
    );

    let bundle = L3dSimBundle::decode(&l3d).expect("sim bundle");
    let joints = &bundle.skins[0].joints;
    assert_eq!(
        joints.iter().map(|j| j.name.as_str()).collect::<Vec<_>>(),
        vec!["root", "child", "leaf"]
    );
    assert!(
        joints
            .iter()
            .enumerate()
            .all(|(i, j)| j.parent.is_none_or(|p| usize::from(p) < i))
    );
    assert_eq!(bundle.sim.sockets[0].bone, Some(1));
    assert_eq!(bundle.clips[0].tracks[0].joint, 1);
    assert_eq!(bundle.clips[0].tracks[0].times_us, vec![0, 1_000_000]);
    assert_eq!(bundle.clips[0].tracks[1].joint, 2);
    assert_eq!(bundle.clips[0].tracks[1].times_us, vec![0, 1_000_000]);
    assert_eq!(
        bundle.clips[0].tracks[2].times_us,
        vec![0, 500_000, 500_000, 1_000_000]
    );

    let meta = view.meta().expect("meta");
    assert_eq!(meta.submeshes[0].bone_palette, vec![1, 0, 2]);
    for step in 0..=20 {
        let t = step * 50_000;
        let orig_p = eval_vec3_track(&clip.tracks[0], t);
        let cook_p = eval_vec3_track(&bundle.clips[0].tracks[0], t);
        assert!((i64::from(orig_p.x.0) - i64::from(cook_p.x.0)).abs() <= 1);
        let orig_q = eval_quat_track(&clip.tracks[1], t);
        let cook_q = eval_quat_track(&bundle.clips[0].tracks[1], t);
        assert!(orig_q.dot_q30(cook_q).abs() >= (1 << 30) - 200_000);
        assert_eq!(
            eval_weight_track(&clip.tracks[2], t, 0),
            eval_weight_track(&bundle.clips[0].tracks[2], t, 0)
        );
    }
}

#[test]
fn cook_model_to_l3d2_is_deterministic_validates_edges_and_spec_parses() {
    let model = base_model(vec![blank_mat()], Vec::new());
    let a = cook_model_to_l3d2(&model, &ModelPackOptions::default()).expect("cook a");
    let b = cook_model_to_l3d2(&model, &ModelPackOptions::default()).expect("cook b");
    assert_eq!(&a[..4], b"L3D2");
    assert_eq!(a, b);
    let view = L3dView::parse(&a).expect("parse");
    view.verify_full_sha256().expect("sha256");
    assert!(view.chunk_entry(*b"EDGE").is_none());
    assert_eq!(view.header().header_flags, 0);

    let with_edges = cook_model_to_l3d2(
        &model,
        &ModelPackOptions {
            keep_edges: true,
            ..ModelPackOptions::default()
        },
    )
    .expect("cook edges");
    let ev = L3dView::parse(&with_edges).expect("parse edges");
    ev.verify_full_sha256().expect("sha256 edges");
    assert_eq!(ev.header().header_flags, 1);
    let edge_raw = ev.chunk_bytes(*b"EDGE").unwrap();
    let decoded_edges = decode_edge_chunk(&edge_raw);
    assert_eq!(decoded_edges.len(), 1);
    assert_eq!(decoded_edges[0], vec![[0, 1], [0, 2], [1, 2]]);

    assert!(
        cook_model_to_l3d2(
            &model,
            &ModelPackOptions {
                max_texture_size: Some(0),
                ..ModelPackOptions::default()
            }
        )
        .is_err()
    );

    let cyclic = ModelAsset3d {
        fingerprint: [1u8; 32],
        sim: empty_sim(),
        submeshes: vec![tri_submesh(None, Some(0), vec![0, 1])],
        materials: Vec::new(),
        textures: Vec::new(),
        skins: vec![SkinBindAsset3d {
            name: "bad".to_owned(),
            joints: vec![
                JointAsset3d {
                    name: "a".to_owned(),
                    parent: Some(1),
                    rest_pos: Vec3Fx::ZERO,
                    rest_rot: QuatFx::IDENTITY,
                    rest_scale: Vec3Fx::ONE,
                    inverse_bind: Affine3::IDENTITY,
                },
                JointAsset3d {
                    name: "b".to_owned(),
                    parent: Some(0),
                    rest_pos: Vec3Fx::ZERO,
                    rest_rot: QuatFx::IDENTITY,
                    rest_scale: Vec3Fx::ONE,
                    inverse_bind: Affine3::IDENTITY,
                },
            ],
            root_transform: Affine3::IDENTITY,
        }],
        clips: Vec::new(),
    };
    assert!(cook_model_to_l3d2(&cyclic, &ModelPackOptions::default()).is_err());

    let minimal: DetailedModelSpec = serde_json::from_str(r#"{"path":"art/a.glb"}"#).unwrap();
    assert_eq!(minimal.max_texture_size, None);
    assert_eq!(minimal.lods, None);
    assert!(!minimal.keep_edges);

    let full_spec: DetailedModelSpec = serde_json::from_str(
        r#"{"path":"art/a.glb","max_texture_size":1024,"lods":[1.0,0.5,0.25],"keep_edges":true}"#,
    )
    .unwrap();
    assert_eq!(full_spec.max_texture_size, Some(1024));
    assert_eq!(full_spec.lods, Some(LodSpec::Ratios(vec![1.0, 0.5, 0.25])));
    assert!(full_spec.keep_edges);

    let off_spec: DetailedModelSpec =
        serde_json::from_str(r#"{"path":"art/a.glb","lods":false}"#).unwrap();
    assert_eq!(off_spec.lods, Some(LodSpec::Enabled(false)));
}

fn decode_edge_chunk(raw: &[u8]) -> Vec<Vec<[u32; 2]>> {
    let read_u32 = |off: usize| u32::from_le_bytes(raw[off..off + 4].try_into().unwrap());
    let submesh_count = read_u32(0) as usize;
    let mut off = 4;
    let mut out = Vec::with_capacity(submesh_count);
    for _ in 0..submesh_count {
        let count = read_u32(off) as usize;
        off += 4;
        assert_eq!(count % 2, 0);
        let mut pairs = Vec::with_capacity(count / 2);
        for _ in 0..count / 2 {
            pairs.push([read_u32(off), read_u32(off + 4)]);
            off += 8;
        }
        out.push(pairs);
    }
    assert_eq!(off, raw.len());
    out
}

#[test]
fn multi_submesh_edge_chunk_frames_each_submesh_separately() {
    let mut quad = tri_submesh(Some(0), None, Vec::new());
    quad.name = "quad".to_owned();
    let v3 = L3dVertexWords {
        pos: [1.0f32, 1.0, 0.0].map(f32::to_bits),
        normal: [0.0f32, 0.0, 1.0].map(f32::to_bits),
        uv0: [1.0f32, 1.0].map(f32::to_bits),
        tangent: [1.0f32, 0.0, 0.0, 1.0].map(f32::to_bits),
        color_rgba8: 0xFFFF_FFFF,
        uv1: [0; 2],
        joints_u8x4: 0,
        weights_unorm16x4: [0, 0],
    };
    quad.vertices.push(v3);
    quad.indices = vec![0, 1, 2, 2, 1, 3];
    let mut model = base_model(vec![blank_mat()], Vec::new());
    model.submeshes.push(quad);
    model.sim.submesh_groups = vec![0, 0];

    let blob = cook_model_to_l3d2(
        &model,
        &ModelPackOptions {
            keep_edges: true,
            ..ModelPackOptions::default()
        },
    )
    .expect("cook multi-submesh edges");
    let view = L3dView::parse(&blob).expect("parse");
    let raw = view.chunk_bytes(*b"EDGE").expect("edge chunk");
    let slices = decode_edge_chunk(&raw);
    assert_eq!(slices.len(), 2);
    assert_eq!(slices[0], vec![[0, 1], [0, 2], [1, 2]]);
    assert_eq!(slices[1].len(), 5);
}

#[test]
fn constant_rotation_baked_track_collapses_to_endpoints() {
    let q = QuatFx::from_axis_angle(Vec3Fx::new(Fx::ZERO, Fx::ONE, Fx::ZERO), Angle(0x1000_0000));
    let n = 256u64;
    let model = ModelAsset3d {
        fingerprint: [5u8; 32],
        sim: empty_sim(),
        submeshes: vec![tri_submesh(None, Some(0), vec![0])],
        materials: Vec::new(),
        textures: Vec::new(),
        skins: vec![SkinBindAsset3d {
            name: "rig".to_owned(),
            joints: vec![JointAsset3d {
                name: "root".to_owned(),
                parent: None,
                rest_pos: Vec3Fx::ZERO,
                rest_rot: QuatFx::IDENTITY,
                rest_scale: Vec3Fx::ONE,
                inverse_bind: Affine3::IDENTITY,
            }],
            root_transform: Affine3::IDENTITY,
        }],
        clips: vec![RawClipAsset3d {
            name: "idle".to_owned(),
            duration_us: (n - 1) * 16_667,
            tracks: vec![RawTrack3d {
                joint: 0,
                interp: RawInterp3d::Linear,
                times_us: (0..n).map(|i| i * 16_667).collect(),
                values: RawTrackKind3d::Rotation(vec![q; n as usize]),
                tangents: None,
            }],
            events: Vec::new(),
        }],
    };
    let blob = cook_model_to_l3d2(&model, &ModelPackOptions::default()).expect("cook idle");
    let bundle = L3dSimBundle::decode(&blob).expect("decode sim");
    assert_eq!(
        bundle.clips[0].tracks[0].times_us,
        vec![0, (n - 1) * 16_667]
    );
}

#[test]
fn decaying_sawtooth_and_long_linear_and_near_boundary_rotation_prune_cleanly() {
    let saw_n = 512usize;
    let mut saw_track = RawTrack3d {
        joint: 0,
        interp: RawInterp3d::Linear,
        times_us: (0..saw_n).map(|i| i as u64 * 1000).collect(),
        values: RawTrackKind3d::Translation(
            (0..saw_n)
                .map(|i| {
                    let y = if i % 2 == 0 {
                        0
                    } else {
                        ((saw_n - i) as i32) * 16
                    };
                    Vec3Fx::new(Fx::ZERO, Fx(y), Fx::ZERO)
                })
                .collect(),
        ),
        tangents: None,
    };
    devtools::models3d_sim_opt::prune_linear_track(&mut saw_track);
    assert_eq!(saw_track.times_us.len(), saw_n);

    // `QuatFx` enforces canonical hemisphere on construction, so exact opposite-sign `-q`
    // cannot exist as a `QuatFx`; cover double-cover near the `w == 0` seam (`[1,0,0,0]` /
    // near-zero `+w` vs tiny `-x` flip) alongside a long 256-key constant run and 1024-key ramp.
    let q_seam = QuatFx::from_q30_normalized(1 << 30, 0, 0, 0);
    let mut rot_track = RawTrack3d {
        joint: 0,
        interp: RawInterp3d::Linear,
        times_us: (0..256u64).map(|i| i * 16_667).collect(),
        values: RawTrackKind3d::Rotation(vec![q_seam; 256]),
        tangents: None,
    };
    devtools::models3d_sim_opt::prune_linear_track(&mut rot_track);
    assert_eq!(rot_track.times_us, vec![0, 255 * 16_667]);

    let ramp_n = 1024usize;
    let mut ramp_track = RawTrack3d {
        joint: 0,
        interp: RawInterp3d::Linear,
        times_us: (0..ramp_n).map(|i| i as u64 * 1000).collect(),
        values: RawTrackKind3d::Translation(
            (0..ramp_n)
                .map(|i| Vec3Fx::new(Fx(i as i32 * 64), Fx::ZERO, Fx::ZERO))
                .collect(),
        ),
        tangents: None,
    };
    devtools::models3d_sim_opt::prune_linear_track(&mut ramp_track);
    assert_eq!(ramp_track.times_us, vec![0, (ramp_n - 1) as u64 * 1000]);
}
