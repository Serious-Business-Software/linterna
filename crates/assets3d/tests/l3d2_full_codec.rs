use assets3d::{
    Asset3dError, AuthoredForward, ChunkCodec, IndexWidth, JointAsset3d, L3d2ChunkSpec,
    L3d2CookedInput, L3d2Header, L3d2MaterialMeta, L3d2Meta, L3d2MipSlice, L3d2Profile,
    L3d2SubmeshMeta, L3d2TexDesc, L3dSimBundle, L3dSkinnedVertex, L3dStaticVertex, L3dView,
    LodRange3d, MaterialAsset3d, MipKind, ModelAsset3d, ModelSimData, RawClipAsset3d, RawEvent3d,
    RawInterp3d, RawTrack3d, RawTrackKind3d, SkinBindAsset3d, Socket3d, SparseMorphDelta,
    SparseMorphTarget, TexFormat, UvTransform3d, VertexFormatId, encode_l3d2, encode_sim0,
    write_l3d2_container,
};
use fixed::{Aabb3, Affine3, Fx, QuatFx, Vec2Fx, Vec3Fx};
use game::Rgba;
use game::d3::AlphaMode3d;
use std::borrow::Cow;

fn assert_invalid_l3d<T: std::fmt::Debug>(res: Result<T, Asset3dError>) {
    assert!(
        matches!(res, Err(Asset3dError::InvalidL3d(_))),
        "expected Err(Asset3dError::InvalidL3d(_)), got {res:?}"
    );
}

fn sample_material(
    base_tex: Option<u32>,
    normal_tex: Option<u32>,
    mr_tex: Option<u32>,
    alpha_mode: AlphaMode3d,
) -> MaterialAsset3d {
    MaterialAsset3d {
        base_color: Rgba::new(220, 180, 140, 255),
        metallic: 64,
        roughness: 180,
        emissive: Rgba::new(10, 20, 30, 255),
        emissive_strength: Fx::from_int(2),
        alpha_mode,
        double_sided: true,
        unlit: false,
        uv_transform: UvTransform3d {
            offset: Vec2Fx::new(Fx(4096), Fx(-2048)),
            scale: Vec2Fx::new(Fx::from_int(2), Fx::ONE),
            rotation: Fx(1024),
            tex_coord: 0,
        },
        base_color_tex: base_tex,
        normal_tex,
        metallic_roughness_tex: mr_tex,
        occlusion_tex: None,
        emissive_tex: None,
    }
}

fn sample_input(geometry_codec: ChunkCodec, tex_codec: ChunkCodec) -> L3d2CookedInput {
    let sim = ModelSimData {
        authored_forward: AuthoredForward::PosZ,
        bounds: Aabb3 {
            min: Vec3Fx::new(Fx::from_int(-1), Fx::ZERO, Fx::from_int(-1)),
            max: Vec3Fx::new(Fx::from_int(1), Fx::from_int(2), Fx::from_int(1)),
        },
        sockets: vec![Socket3d {
            name: "grip".to_owned(),
            bone: Some(1),
            local_pos: Vec3Fx::new(Fx::ZERO, Fx::ONE, Fx::ZERO),
            local_rot: QuatFx::IDENTITY,
        }],
        equipment_sets: Vec::new(),
        submesh_groups: vec![0, 1],
        colliders: Vec::new(),
    };
    let skins = vec![SkinBindAsset3d {
        name: "body_rig".to_owned(),
        root_transform: Affine3::IDENTITY,
        joints: vec![
            JointAsset3d {
                name: "root".to_owned(),
                parent: None,
                rest_pos: Vec3Fx::ZERO,
                rest_rot: QuatFx::IDENTITY,
                rest_scale: Vec3Fx::ONE,
                inverse_bind: Affine3::IDENTITY,
            },
            JointAsset3d {
                name: "head".to_owned(),
                parent: Some(0),
                rest_pos: Vec3Fx::new(Fx::ZERO, Fx::ONE, Fx::ZERO),
                rest_rot: QuatFx::IDENTITY,
                rest_scale: Vec3Fx::ONE,
                inverse_bind: Affine3::IDENTITY,
            },
        ],
    }];
    let clips = vec![RawClipAsset3d {
        name: "idle".to_owned(),
        duration_us: 1_000_000,
        tracks: vec![RawTrack3d {
            joint: 0,
            interp: RawInterp3d::Linear,
            times_us: vec![0, 500_000],
            values: RawTrackKind3d::Translation(vec![
                Vec3Fx::ZERO,
                Vec3Fx::new(Fx::ZERO, Fx(8192), Fx::ZERO),
            ]),
            tangents: None,
        }],
        events: vec![RawEvent3d {
            time_us: 250_000,
            name: "pulse".to_owned(),
        }],
    }];
    let sim_bundle = L3dSimBundle {
        sim_fingerprint: [0xA5; 32],
        sim,
        skins,
        clips,
        morph_count: 2,
        default_morph_weights: vec![Fx(16384), Fx::ZERO],
    };

    let mut vertex_bytes = Vec::new();
    for i in 0..4u32 {
        let v = L3dStaticVertex {
            pos: [i, 0, 0],
            qtangent: [0, 0, 0, 32767],
            color: [255, 255, 255, 255],
            uv0: [i, 1],
        };
        vertex_bytes.extend_from_slice(bytemuck::bytes_of(&v));
    }
    let skinned_offset = vertex_bytes.len() as u32;
    for i in 0..3u32 {
        let v = L3dSkinnedVertex {
            pos: [i, 1, 0],
            qtangent: [0, 0, 0, 32767],
            color: [200, 220, 240, 255],
            uv0: [i, 2],
            joints: [0, 1, 0, 0],
            weights: [40000, 25535, 0, 0],
        };
        vertex_bytes.extend_from_slice(bytemuck::bytes_of(&v));
    }

    let mut index_bytes = Vec::new();
    for idx in [0u16, 1, 2, 0, 2, 3, 0, 1, 3] {
        index_bytes.extend_from_slice(&idx.to_le_bytes());
    }
    while !index_bytes.len().is_multiple_of(4) {
        index_bytes.push(0);
    }
    let skinned_index_offset = index_bytes.len() as u32;
    for idx in [0u32, 1, 2] {
        index_bytes.extend_from_slice(&idx.to_le_bytes());
    }

    let tex_bytes = (0u8..120).collect::<Vec<u8>>();
    let textures = vec![
        L3d2TexDesc {
            width: 4,
            height: 4,
            format: TexFormat::Rgba8Srgb,
            mip_kind: MipKind::Color,
            mips: vec![
                L3d2MipSlice {
                    byte_offset: 0,
                    byte_len: 64,
                    width: 4,
                    height: 4,
                },
                L3d2MipSlice {
                    byte_offset: 64,
                    byte_len: 16,
                    width: 2,
                    height: 2,
                },
            ],
        },
        L3d2TexDesc {
            width: 4,
            height: 4,
            format: TexFormat::Rg8,
            mip_kind: MipKind::Normal,
            mips: vec![
                L3d2MipSlice {
                    byte_offset: 80,
                    byte_len: 32,
                    width: 4,
                    height: 4,
                },
                L3d2MipSlice {
                    byte_offset: 112,
                    byte_len: 8,
                    width: 2,
                    height: 2,
                },
            ],
        },
    ];

    let materials = vec![
        L3d2MaterialMeta {
            mat: sample_material(Some(0), Some(1), Some(1), AlphaMode3d::Opaque),
            normal_is_rg: true,
            mr_is_rg: true,
        },
        L3d2MaterialMeta {
            mat: sample_material(Some(0), None, None, AlphaMode3d::Mask { cutoff: 128 }),
            normal_is_rg: false,
            mr_is_rg: false,
        },
    ];

    let submeshes = vec![
        L3d2SubmeshMeta {
            name: "chassis".to_owned(),
            part_order: Some(1),
            group: 0,
            material: Some(0),
            skin: None,
            bone_palette: Vec::new(),
            vertex_format: VertexFormatId::Static32,
            vertex_offset: 0,
            vertex_count: 4,
            index_width: IndexWidth::U16,
            index_byte_offset: 0,
            lods: vec![
                LodRange3d {
                    index_offset: 0,
                    index_count: 6,
                    max_screen_error_px: 0,
                    min_distance_fx: Fx::ZERO,
                },
                LodRange3d {
                    index_offset: 6,
                    index_count: 3,
                    max_screen_error_px: 4,
                    min_distance_fx: Fx::from_int(12),
                },
            ],
            morph_names: Vec::new(),
            default_morph_weights: Vec::new(),
        },
        L3d2SubmeshMeta {
            name: "head".to_owned(),
            part_order: Some(2),
            group: 1,
            material: Some(1),
            skin: Some(0),
            bone_palette: vec![0, 1],
            vertex_format: VertexFormatId::Skinned44,
            vertex_offset: skinned_offset,
            vertex_count: 3,
            index_width: IndexWidth::U32,
            index_byte_offset: skinned_index_offset,
            lods: vec![LodRange3d {
                index_offset: 0,
                index_count: 3,
                max_screen_error_px: 0,
                min_distance_fx: Fx::ZERO,
            }],
            morph_names: vec!["blink".to_owned(), "smile".to_owned()],
            default_morph_weights: vec![Fx(16384), Fx::ZERO],
        },
    ];

    let morphs = vec![
        Vec::new(),
        vec![
            SparseMorphTarget {
                name: "blink".to_owned(),
                pos_scale: [1, 2, 3],
                nrm_scale: [4, 5, 6],
                tan_scale: [7, 8, 9],
                entries: vec![
                    SparseMorphDelta {
                        vertex_index: 0,
                        dpos: [10, -20, 30],
                        dnrm: Some([1, -2, 3]),
                        dtan: Some([-4, 5, -6]),
                    },
                    SparseMorphDelta {
                        vertex_index: 2,
                        dpos: [0, 15, -30],
                        dnrm: Some([0, 7, 0]),
                        dtan: Some([8, 0, -8]),
                    },
                ],
            },
            SparseMorphTarget {
                name: "smile".to_owned(),
                pos_scale: [11, 12, 13],
                nrm_scale: [0, 0, 0],
                tan_scale: [0, 0, 0],
                entries: vec![SparseMorphDelta {
                    vertex_index: 1,
                    dpos: [-120, 40, 0],
                    dnrm: None,
                    dtan: None,
                }],
            },
        ],
    ];

    L3d2CookedInput {
        profile: L3d2Profile::Portable,
        render_fingerprint: [0x5A; 32],
        sim: sim_bundle,
        meta: L3d2Meta {
            submeshes,
            materials,
            textures,
        },
        vertex_bytes,
        index_bytes,
        morphs,
        tex_bytes,
        debug_edges: None,
        geometry_codec,
        tex_codec,
    }
}

fn repack_with_override(base: &[u8], tag_override: [u8; 4], raw_override: &[u8]) -> Vec<u8> {
    let view = L3dView::parse(base).expect("parse base");
    let tags = [*b"SIM0", *b"META", *b"VERT", *b"INDX", *b"MRPH", *b"TEXD"];
    let mut owned = Vec::new();
    for tag in tags {
        if tag == tag_override {
            owned.push((tag, raw_override.to_vec()));
        } else if let Ok(data) = view.chunk_bytes(tag) {
            owned.push((tag, data.into_owned()));
        }
    }
    let specs: Vec<L3d2ChunkSpec<'_>> = owned
        .iter()
        .map(|(tag, raw)| L3d2ChunkSpec {
            tag: *tag,
            codec: ChunkCodec::Raw,
            align_log2: 4,
            flags: 0,
            raw,
        })
        .collect();
    let header = L3d2Header {
        header_flags: view.header().header_flags,
        profile: view.header().profile,
        chunk_count: 0,
        total_byte_len: 0,
        sim_fingerprint: view.header().sim_fingerprint,
        render_fingerprint: view.header().render_fingerprint,
        sim_sha256: [0; 32],
    };
    write_l3d2_container(&header, &specs).expect("repack")
}

#[test]
fn encode_l3d2_round_trips_full_model_deterministically() {
    let input = sample_input(ChunkCodec::Deflate, ChunkCodec::Deflate);
    let a = encode_l3d2(&input).expect("encode a");
    let b = encode_l3d2(&input).expect("encode b");
    assert_eq!(a, b);

    let view = L3dView::parse(&a).expect("parse");
    view.verify_full_sha256().expect("sha256");
    assert_eq!(view.header().header_flags, 0);
    assert_eq!(view.header().profile, L3d2Profile::Portable);
    assert_eq!(view.header().sim_fingerprint, input.sim.sim_fingerprint);
    assert_eq!(view.header().render_fingerprint, input.render_fingerprint);
    assert!(view.chunk_entry(*b"MRPH").is_some());
    assert!(view.chunk_entry(*b"EDGE").is_none());
    assert!(matches!(
        view.chunk_bytes(*b"SIM0").expect("sim0"),
        Cow::Borrowed(_)
    ));
    assert!(matches!(
        view.chunk_bytes(*b"VERT").expect("vert"),
        Cow::Owned(_)
    ));
    assert!(matches!(
        view.chunk_bytes(*b"INDX").expect("indx"),
        Cow::Owned(_)
    ));
    assert!(matches!(
        view.chunk_bytes(*b"MRPH").expect("mrph"),
        Cow::Owned(_)
    ));
    assert!(matches!(
        view.chunk_bytes(*b"TEXD").expect("texd"),
        Cow::Owned(_)
    ));

    assert_eq!(view.meta().expect("meta"), input.meta);
    assert_eq!(view.decode_morphs().expect("morphs"), input.morphs);
    assert_eq!(
        view.chunk_bytes(*b"VERT").expect("vert").as_ref(),
        input.vertex_bytes.as_slice()
    );
    assert_eq!(
        view.chunk_bytes(*b"INDX").expect("indx").as_ref(),
        input.index_bytes.as_slice()
    );
    assert_eq!(
        view.chunk_bytes(*b"TEXD").expect("texd").as_ref(),
        input.tex_bytes.as_slice()
    );

    let raw_input = sample_input(ChunkCodec::Raw, ChunkCodec::Raw);
    let raw_bytes = encode_l3d2(&raw_input).expect("encode raw");
    let raw_view = L3dView::parse(&raw_bytes).expect("parse raw");
    assert!(matches!(
        raw_view.chunk_bytes(*b"VERT").expect("vert"),
        Cow::Borrowed(_)
    ));
    assert!(matches!(
        raw_view.chunk_bytes(*b"INDX").expect("indx"),
        Cow::Borrowed(_)
    ));
    assert!(matches!(
        raw_view.chunk_bytes(*b"MRPH").expect("mrph"),
        Cow::Borrowed(_)
    ));
    assert!(matches!(
        raw_view.chunk_bytes(*b"TEXD").expect("texd"),
        Cow::Borrowed(_)
    ));

    let mut with_edges = input.clone();
    with_edges.debug_edges = Some(vec![0, 1, 1, 2, 2, 0]);
    let edge_bytes = encode_l3d2(&with_edges).expect("encode edges");
    let edge_view = L3dView::parse(&edge_bytes).expect("parse edges");
    assert_eq!(edge_view.header().header_flags, 1);
    assert_eq!(
        edge_view.chunk_bytes(*b"EDGE").expect("edge").as_ref(),
        &[0, 1, 1, 2, 2, 0]
    );

    let mut no_morph = input;
    for sm in &mut no_morph.meta.submeshes {
        sm.morph_names.clear();
        sm.default_morph_weights.clear();
    }
    no_morph.morphs.clear();
    no_morph.sim.morph_count = 0;
    no_morph.sim.default_morph_weights.clear();
    let nm_bytes = encode_l3d2(&no_morph).expect("encode no morph");
    let nm_view = L3dView::parse(&nm_bytes).expect("parse no morph");
    assert!(nm_view.chunk_entry(*b"MRPH").is_none());
    assert!(nm_view.decode_morphs().expect("decode empty").is_empty());
}

#[test]
fn model_asset_decode_l3d_populates_metadata_from_l3d2() {
    let input = sample_input(ChunkCodec::Deflate, ChunkCodec::Deflate);
    let blob = encode_l3d2(&input).expect("encode");

    let model = ModelAsset3d::decode_l3d(&blob).expect("decode_l3d");
    assert_eq!(model.fingerprint, input.sim.sim_fingerprint);
    assert_eq!(model.sim, input.sim.sim);
    assert_eq!(model.skins, input.sim.skins);
    assert_eq!(model.clips, input.sim.clips);
    assert_eq!(
        model.materials,
        input
            .meta
            .materials
            .iter()
            .map(|m| m.mat.clone())
            .collect::<Vec<_>>()
    );
    assert_eq!(model.textures.len(), 2);
    assert_eq!(model.textures[0].rgba, input.tex_bytes[..64]);
    // Roughness and metalness, back in green and blue.
    assert_eq!(
        model.textures[1].rgba[..8],
        [255, 80, 81, 255, 255, 82, 83, 255]
    );
    assert_eq!(model.submeshes.len(), 2);

    let s0 = &model.submeshes[0];
    assert_eq!(s0.name, "chassis");
    assert_eq!(s0.part_order, Some(1));
    assert_eq!(s0.group, 0);
    assert_eq!(s0.material, Some(0));
    assert_eq!(s0.skin, None);
    assert!(s0.bone_palette.is_empty());
    assert_eq!(s0.vertices.len(), 4);
    assert_eq!(s0.vertices[3].pos, [3, 0, 0]);
    assert_eq!(s0.indices, [0, 1, 2, 0, 2, 3]);
    assert!(s0.morph_targets.is_empty());
    assert!(s0.default_morph_weights.is_empty());

    let s1 = &model.submeshes[1];
    assert_eq!(s1.name, "head");
    assert_eq!(s1.part_order, Some(2));
    assert_eq!(s1.group, 1);
    assert_eq!(s1.material, Some(1));
    assert_eq!(s1.skin, Some(0));
    assert_eq!(s1.bone_palette, vec![0, 1]);
    assert_eq!(s1.vertices.len(), 3);
    assert_eq!(s1.vertices[2].pos, [2, 1, 0]);
    assert_eq!(s1.vertices[2].weights_unorm16x4, [40000 | (25535 << 16), 0]);
    assert_eq!(s1.indices, [0, 1, 2]);
    assert_eq!(
        s1.morph_targets
            .iter()
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>(),
        vec!["blink", "smile"]
    );
    let blink = &s1.morph_targets[0];
    assert_eq!(blink.pos_deltas[0], [10, 40 | (1 << 31), 90]);
    assert_eq!(blink.pos_deltas[1], [0; 3]);
    assert_eq!(blink.normal_deltas[2], [0, 35, 0]);
    assert_eq!(blink.tangent_deltas[2], [56, 0, 72 | (1 << 31)]);
    assert!(s1.morph_targets[1].normal_deltas.is_empty());
    assert_eq!(s1.default_morph_weights, vec![Fx(16384), Fx::ZERO]);

    let (fp, sim) = ModelAsset3d::decode_l3d_sim(&blob).expect("decode_l3d_sim");
    assert_eq!(fp, input.sim.sim_fingerprint);
    assert_eq!(sim, input.sim.sim);
}

#[test]
fn invalid_meta_and_morph_bounds_return_invalid_l3d() {
    let base = sample_input(ChunkCodec::Raw, ChunkCodec::Raw);
    let good = encode_l3d2(&base).expect("good");

    let mut bad = base.clone();
    bad.meta.submeshes[1].vertex_count = 4;
    assert_invalid_l3d(encode_l3d2(&bad));

    let mut bad = base.clone();
    bad.meta.submeshes[0].vertex_offset = u32::MAX;
    assert_invalid_l3d(encode_l3d2(&bad));

    let mut bad = base.clone();
    bad.meta.submeshes[0].lods[1].index_count = 99;
    assert_invalid_l3d(encode_l3d2(&bad));

    let mut bad = base.clone();
    bad.meta.submeshes[0].lods[0].index_offset = u32::MAX;
    assert_invalid_l3d(encode_l3d2(&bad));

    let mut bad = base.clone();
    bad.meta.textures[1].mips[1].byte_len = 17;
    assert_invalid_l3d(encode_l3d2(&bad));

    let mut bad = base.clone();
    bad.meta.textures[0].mips[0].byte_offset = u32::MAX;
    assert_invalid_l3d(encode_l3d2(&bad));

    let mut bad = base.clone();
    bad.meta.submeshes[0].material = Some(2);
    assert_invalid_l3d(encode_l3d2(&bad));

    let mut bad = base.clone();
    bad.meta.materials[0].mat.normal_tex = Some(2);
    assert_invalid_l3d(encode_l3d2(&bad));

    let mut bad = base.clone();
    bad.morphs[1][0].entries[1].vertex_index = 3;
    assert_invalid_l3d(encode_l3d2(&bad));

    let mut bad = base.clone();
    bad.morphs[1][0].entries[1].vertex_index = 0;
    assert_invalid_l3d(encode_l3d2(&bad));

    // Also verify L3dView rejects corrupt VERT/INDX/TEXD/MRPH even with valid container CRCs.
    let short_vert = repack_with_override(&good, *b"VERT", &base.vertex_bytes[..100]);
    assert_invalid_l3d(L3dView::parse(&short_vert).expect("parse").meta());

    let short_indx = repack_with_override(&good, *b"INDX", &base.index_bytes[..10]);
    assert_invalid_l3d(L3dView::parse(&short_indx).expect("parse").meta());

    let short_texd = repack_with_override(&good, *b"TEXD", &base.tex_bytes[..80]);
    assert_invalid_l3d(L3dView::parse(&short_texd).expect("parse").meta());

    let mut view_bad_mrph = L3dView::parse(&good)
        .expect("parse")
        .chunk_bytes(*b"MRPH")
        .expect("mrph")
        .into_owned();
    let last_idx = view_bad_mrph.len() - 10;
    view_bad_mrph[last_idx..last_idx + 4].copy_from_slice(&99u32.to_le_bytes());
    let bad_mrph_blob = repack_with_override(&good, *b"MRPH", &view_bad_mrph);
    assert_invalid_l3d(
        L3dView::parse(&bad_mrph_blob)
            .expect("parse")
            .decode_morphs(),
    );

    let gview = L3dView::parse(&good).expect("parse");
    let no_mrph_specs = [
        L3d2ChunkSpec {
            tag: *b"SIM0",
            codec: ChunkCodec::Raw,
            align_log2: 4,
            flags: 0,
            raw: &encode_sim0(&base.sim),
        },
        L3d2ChunkSpec {
            tag: *b"META",
            codec: ChunkCodec::Raw,
            align_log2: 4,
            flags: 0,
            raw: &gview.chunk_bytes(*b"META").expect("meta"),
        },
        L3d2ChunkSpec {
            tag: *b"VERT",
            codec: ChunkCodec::Raw,
            align_log2: 4,
            flags: 0,
            raw: &base.vertex_bytes,
        },
        L3d2ChunkSpec {
            tag: *b"INDX",
            codec: ChunkCodec::Raw,
            align_log2: 4,
            flags: 0,
            raw: &base.index_bytes,
        },
        L3d2ChunkSpec {
            tag: *b"TEXD",
            codec: ChunkCodec::Raw,
            align_log2: 4,
            flags: 0,
            raw: &base.tex_bytes,
        },
    ];
    let header = L3d2Header {
        header_flags: 0,
        profile: L3d2Profile::Portable,
        chunk_count: 0,
        total_byte_len: 0,
        sim_fingerprint: base.sim.sim_fingerprint,
        render_fingerprint: base.render_fingerprint,
        sim_sha256: [0; 32],
    };
    let missing_mrph = write_l3d2_container(&header, &no_mrph_specs).expect("write");
    assert_invalid_l3d(
        L3dView::parse(&missing_mrph)
            .expect("parse")
            .decode_morphs(),
    );

    let mut bad_skin = base.clone();
    bad_skin.meta.submeshes[1].skin = Some(3);
    assert_invalid_l3d(encode_l3d2(&bad_skin));

    let mut bad_pal = base;
    bad_pal.meta.submeshes[1].bone_palette = vec![0, 5];
    assert_invalid_l3d(encode_l3d2(&bad_pal));
}

#[test]
fn meta_and_morph_reject_weights_align_trailing_missing_chunks_flags_names_and_enums() {
    let base = sample_input(ChunkCodec::Raw, ChunkCodec::Raw);
    let good = encode_l3d2(&base).expect("good");
    let gview = L3dView::parse(&good).expect("parse");

    // 1. default_morph_weights length mismatch (non-empty and != morph_names.len()).
    let mut bad = base.clone();
    bad.meta.submeshes[1].default_morph_weights = vec![Fx::ONE];
    assert!(matches!(
        encode_l3d2(&bad),
        Err(Asset3dError::InvalidL3d("morph weights"))
    ));
    let mut bad = base.clone();
    bad.meta.submeshes[0].default_morph_weights = vec![Fx::ZERO];
    assert!(matches!(
        encode_l3d2(&bad),
        Err(Asset3dError::InvalidL3d("morph weights"))
    ));

    // 2. Misaligned vertex_offset and index_byte_offset.
    let mut bad = base.clone();
    bad.meta.submeshes[1].vertex_offset = 129;
    assert!(matches!(
        encode_l3d2(&bad),
        Err(Asset3dError::InvalidL3d("offset align"))
    ));
    let mut bad = base.clone();
    bad.meta.submeshes[1].index_byte_offset = 18;
    assert!(matches!(
        encode_l3d2(&bad),
        Err(Asset3dError::InvalidL3d("offset align"))
    ));

    // 3. Trailing bytes in META and MRPH.
    let mut meta_trail = gview.chunk_bytes(*b"META").expect("meta").into_owned();
    meta_trail.push(0);
    let bad_meta = repack_with_override(&good, *b"META", &meta_trail);
    assert!(matches!(
        L3dView::parse(&bad_meta).expect("parse").meta(),
        Err(Asset3dError::InvalidL3d("trailing"))
    ));
    let mut mrph_trail = gview.chunk_bytes(*b"MRPH").expect("mrph").into_owned();
    mrph_trail.push(0);
    let bad_mrph = repack_with_override(&good, *b"MRPH", &mrph_trail);
    assert!(matches!(
        L3dView::parse(&bad_mrph).expect("parse").decode_morphs(),
        Err(Asset3dError::InvalidL3d("trailing"))
    ));

    // 4. Missing VERT, INDX, or TEXD chunks in L3dView::meta().
    let sim_raw = encode_sim0(&base.sim);
    let meta_raw = gview.chunk_bytes(*b"META").expect("meta").into_owned();
    let all_chunks = [
        (*b"SIM0", sim_raw.as_slice()),
        (*b"META", meta_raw.as_slice()),
        (*b"VERT", base.vertex_bytes.as_slice()),
        (*b"INDX", base.index_bytes.as_slice()),
        (*b"TEXD", base.tex_bytes.as_slice()),
    ];
    let header = L3d2Header {
        header_flags: 0,
        profile: L3d2Profile::Portable,
        chunk_count: 0,
        total_byte_len: 0,
        sim_fingerprint: base.sim.sim_fingerprint,
        render_fingerprint: base.render_fingerprint,
        sim_sha256: [0; 32],
    };
    for omit in [*b"VERT", *b"INDX", *b"TEXD"] {
        let specs: Vec<L3d2ChunkSpec<'_>> = all_chunks
            .iter()
            .filter(|(tag, _)| *tag != omit)
            .map(|(tag, raw)| L3d2ChunkSpec {
                tag: *tag,
                codec: ChunkCodec::Raw,
                align_log2: 4,
                flags: 0,
                raw,
            })
            .collect();
        let blob = write_l3d2_container(&header, &specs).expect("write");
        assert!(matches!(
            L3dView::parse(&blob).expect("parse").meta(),
            Err(Asset3dError::InvalidL3d("missing chunk"))
        ));
    }

    // 5. dnrm / dtan presence mismatch vs nrm_scale / tan_scale in encode_l3d2.
    let mut bad = base.clone();
    bad.morphs[1][0].entries[0].dnrm = None;
    assert!(matches!(
        encode_l3d2(&bad),
        Err(Asset3dError::InvalidL3d("morph flags"))
    ));
    let mut bad = base.clone();
    bad.morphs[1][0].entries[0].dtan = None;
    assert!(matches!(
        encode_l3d2(&bad),
        Err(Asset3dError::InvalidL3d("morph flags"))
    ));
    let mut bad = base.clone();
    bad.morphs[1][1].entries[0].dnrm = Some([1, 2, 3]);
    assert!(matches!(
        encode_l3d2(&bad),
        Err(Asset3dError::InvalidL3d("morph flags"))
    ));

    // 6. Morph target name mismatch in encode_l3d2.
    let mut bad = base;
    bad.morphs[1][1].name = "frown".to_owned();
    assert!(matches!(
        encode_l3d2(&bad),
        Err(Asset3dError::InvalidL3d("morph name"))
    ));

    // 7. Invalid enum discriminants in META (VertexFormatId, IndexWidth, TexFormat, MipKind).
    let tex0_off = meta_raw.len() - 68;
    for (offset, expected_msg) in [
        (29usize, "vertex format"),
        (38usize, "index width"),
        (tex0_off + 4, "texture format"),
        (tex0_off + 5, "mip kind"),
    ] {
        let mut tampered = meta_raw.clone();
        assert_eq!(tampered[offset], 0, "unexpected discriminant at {offset}");
        tampered[offset] = 99;
        let blob = repack_with_override(&good, *b"META", &tampered);
        let res = L3dView::parse(&blob).expect("parse").meta();
        assert!(
            matches!(res, Err(Asset3dError::InvalidL3d(msg)) if msg == expected_msg),
            "expected InvalidL3d({expected_msg:?}) at offset {offset}, got {res:?}"
        );
    }
}
