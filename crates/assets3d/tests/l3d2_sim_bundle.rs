use assets3d::{
    Asset3dError, AuthoredForward, ChunkCodec, ColliderTag3d, EquipmentSet3d, ExtractedCollider3d,
    JointAsset3d, L3D2_HEADER_LEN, L3d2ChunkSpec, L3d2Header, L3d2Profile, L3dSimBundle,
    ModelAsset3d, ModelSimData, RawClipAsset3d, RawEvent3d, RawInterp3d, RawTangentData3d,
    RawTangents3d, RawTrack3d, RawTrackKind3d, SkinBindAsset3d, Socket3d, decode_sim0, encode_sim0,
    pack_quat_s3, unpack_quat_s3, write_l3d2_container,
};
use fixed::{Aabb3, Affine3, Angle, Fx, QuatFx, Vec3Fx};
use serde_json::json;

fn fx(v: i32) -> Fx {
    Fx::from_int(v)
}

fn v3(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(fx(x), fx(y), fx(z))
}

fn assert_quat_close(actual: QuatFx, expected: QuatFx, max_err: f64) {
    let a = actual.components_q30();
    let e = expected.components_q30();
    let inv = 1.0 / f64::from(QuatFx::ONE_Q30);
    let pos_err = (0..4)
        .map(|i| (f64::from(a[i]) - f64::from(e[i])).abs() * inv)
        .fold(0.0f64, f64::max);
    let neg_err = (0..4)
        .map(|i| (f64::from(a[i]) + f64::from(e[i])).abs() * inv)
        .fold(0.0f64, f64::max);
    let err = pos_err.min(neg_err);
    assert!(
        err <= max_err,
        "quat mismatch: actual={a:?} expected={e:?} max_component_err={err}"
    );
}

fn assert_invalid_l3d<T: std::fmt::Debug>(res: Result<T, Asset3dError>) {
    assert!(
        matches!(res, Err(Asset3dError::InvalidL3d(_))),
        "expected Err(Asset3dError::InvalidL3d(_)), got {res:?}"
    );
}

fn sample_bundle() -> L3dSimBundle {
    let q_id = QuatFx::IDENTITY;
    let q_x = QuatFx::from_axis_angle(v3(1, 0, 0), Angle::from_degrees(60));
    let q_neg = QuatFx::from_q30_normalized(-800, 200, 300, 489);
    let q_neg_w = QuatFx::from_q30_normalized(200, -300, 400, -500);
    let sim = ModelSimData {
        authored_forward: AuthoredForward::NegZ,
        bounds: Aabb3 {
            min: v3(-1, 0, -2),
            max: v3(1, 3, 2),
        },
        sockets: vec![
            Socket3d {
                name: "hand_r".to_owned(),
                bone: Some(2),
                local_pos: Vec3Fx::new(Fx(16384), fx(1), Fx(-8192)),
                local_rot: q_x,
            },
            Socket3d {
                name: "origin".to_owned(),
                bone: None,
                local_pos: Vec3Fx::ZERO,
                local_rot: q_id,
            },
        ],
        equipment_sets: vec![EquipmentSet3d {
            id: "armor".to_owned(),
            parts: vec!["helm".to_owned(), "plate".to_owned()],
            group: 1,
        }],
        submesh_groups: vec![0, 1, 0],
        colliders: vec![
            ExtractedCollider3d {
                name: "body-convex".to_owned(),
                kind: ColliderTag3d::Convex,
                aabb: Aabb3 {
                    min: v3(-1, 0, -1),
                    max: v3(1, 2, 1),
                },
                hull_points: vec![v3(-1, 0, 0), v3(1, 0, 0), v3(0, 2, 0)],
            },
            ExtractedCollider3d {
                name: "floor-trimesh".to_owned(),
                kind: ColliderTag3d::TriMesh,
                aabb: Aabb3 {
                    min: v3(-2, 0, -2),
                    max: v3(2, 0, 2),
                },
                hull_points: vec![v3(-2, 0, -2), v3(2, 0, 2)],
            },
            ExtractedCollider3d {
                name: "aura-trigger".to_owned(),
                kind: ColliderTag3d::Trigger,
                aabb: Aabb3 {
                    min: v3(-3, 0, -3),
                    max: v3(3, 3, 3),
                },
                hull_points: vec![],
            },
        ],
    };
    let skins = vec![SkinBindAsset3d {
        name: "rig_main".to_owned(),
        root_transform: Affine3::from_trs(v3(0, 1, 0), q_x, Vec3Fx::ONE),
        joints: vec![
            JointAsset3d {
                name: "root".to_owned(),
                parent: None,
                rest_pos: Vec3Fx::ZERO,
                rest_rot: q_id,
                rest_scale: Vec3Fx::ONE,
                inverse_bind: Affine3::IDENTITY,
            },
            JointAsset3d {
                name: "spine".to_owned(),
                parent: Some(0),
                rest_pos: v3(0, 1, 0),
                rest_rot: q_neg,
                rest_scale: Vec3Fx::ONE,
                inverse_bind: Affine3::from_trs(v3(0, -1, 0), q_id, Vec3Fx::ONE),
            },
            JointAsset3d {
                name: "hand".to_owned(),
                parent: Some(1),
                rest_pos: v3(1, 0, 0),
                rest_rot: q_neg_w,
                rest_scale: v3(1, 2, 1),
                inverse_bind: Affine3::from_trs(v3(-1, -1, 0), q_neg_w.conjugate(), Vec3Fx::ONE),
            },
        ],
    }];
    let clips = vec![RawClipAsset3d {
        name: "stride".to_owned(),
        duration_us: 5_000_016_667,
        tracks: vec![
            RawTrack3d {
                joint: 0,
                interp: RawInterp3d::Step,
                times_us: vec![0, 16_667, 33_333],
                values: RawTrackKind3d::Translation(vec![v3(0, 0, 0), v3(1, 0, 0), v3(2, 0, 0)]),
                tangents: None,
            },
            RawTrack3d {
                joint: 1,
                interp: RawInterp3d::Linear,
                times_us: vec![0, 5_000_000_000],
                values: RawTrackKind3d::Rotation(vec![q_neg, q_neg_w]),
                tangents: None,
            },
            RawTrack3d {
                joint: 2,
                interp: RawInterp3d::CubicSpline,
                times_us: vec![0, 250_000, 500_000],
                values: RawTrackKind3d::Rotation(vec![q_id, q_x, q_neg_w]),
                tangents: Some(RawTangents3d {
                    in_tangent: RawTangentData3d::Quat4(vec![
                        [11, -22, 33, 44],
                        [-55, 66, -77, 88],
                        [99, 100, -101, 102],
                    ]),
                    out_tangent: RawTangentData3d::Quat4(vec![
                        [1, 2, 3, 4],
                        [5, 6, 7, 8],
                        [-9, -10, -11, -12],
                    ]),
                }),
            },
            RawTrack3d {
                joint: 0,
                interp: RawInterp3d::CubicSpline,
                times_us: vec![0, 100_000],
                values: RawTrackKind3d::Scale(vec![v3(1, 1, 1), v3(2, 1, 2)]),
                tangents: Some(RawTangents3d {
                    in_tangent: RawTangentData3d::Vec3(vec![v3(0, 1, 0), v3(1, 0, 1)]),
                    out_tangent: RawTangentData3d::Vec3(vec![v3(0, -1, 0), v3(-1, 0, -1)]),
                }),
            },
            RawTrack3d {
                joint: 0,
                interp: RawInterp3d::CubicSpline,
                times_us: vec![42_000],
                values: RawTrackKind3d::Weights {
                    targets: 2,
                    values: vec![Fx(12345), Fx(54321)],
                },
                tangents: Some(RawTangents3d {
                    in_tangent: RawTangentData3d::Weights(vec![Fx(7), Fx(-9)]),
                    out_tangent: RawTangentData3d::Weights(vec![Fx(13), Fx(17)]),
                }),
            },
        ],
        events: vec![
            RawEvent3d {
                time_us: 16_667,
                name: "footstep_l".to_owned(),
            },
            RawEvent3d {
                time_us: 5_000_000_000,
                name: "land".to_owned(),
            },
        ],
    }];
    L3dSimBundle {
        sim_fingerprint: [0xAB; 32],
        sim,
        skins,
        clips,
        morph_count: 2,
        default_morph_weights: vec![Fx(8192), Fx(24576)],
    }
}

fn header_for(sim_fingerprint: [u8; 32]) -> L3d2Header {
    L3d2Header {
        header_flags: 0,
        profile: L3d2Profile::Portable,
        chunk_count: 0,
        total_byte_len: 0,
        sim_fingerprint,
        render_fingerprint: [0xCD; 32],
        sim_sha256: [0; 32],
    }
}

fn pack_glb(json: serde_json::Value, bin: &[u8]) -> Vec<u8> {
    let mut j_pad = serde_json::to_vec(&json).expect("json");
    while !j_pad.len().is_multiple_of(4) {
        j_pad.push(b' ');
    }
    let mut b_pad = bin.to_vec();
    while !b_pad.len().is_multiple_of(4) {
        b_pad.push(0);
    }
    let total = 12 + 8 + j_pad.len() + 8 + b_pad.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(j_pad.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    out.extend_from_slice(&j_pad);
    out.extend_from_slice(&(b_pad.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E_4942u32.to_le_bytes());
    out.extend_from_slice(&b_pad);
    out
}

#[test]
fn pack_and_unpack_quat_s3_roundtrips_and_rejects_invalid_encodings() {
    let samples = [
        QuatFx::IDENTITY,
        QuatFx::from_axis_angle(v3(1, 0, 0), Angle::from_degrees(90)),
        QuatFx::from_axis_angle(v3(0, 1, 0), Angle::from_degrees(90)),
        QuatFx::from_axis_angle(v3(0, 0, 1), Angle::from_degrees(90)),
        QuatFx::from_axis_angle(v3(1, 0, 0), Angle::from_degrees(180)),
        QuatFx::from_axis_angle(v3(0, 1, 0), Angle::from_degrees(180)),
        QuatFx::from_axis_angle(v3(0, 0, 1), Angle::from_degrees(180)),
        QuatFx::from_axis_angle(v3(1, 1, 1), Angle::from_degrees(120)),
        QuatFx::from_q30_normalized(1, 1, 1, 1),
        QuatFx::from_q30_normalized(1, 1, 0, 0),
        QuatFx::from_q30_normalized(200, -300, 400, -500),
        QuatFx::from_q30_normalized(-800, 200, 300, 489),
        QuatFx::from_q30_normalized(-500_000_000, 930_600_000, 0, 100),
    ];
    for q in samples {
        let packed = pack_quat_s3(q);
        let unpacked = unpack_quat_s3(packed).expect("valid quat");
        assert_quat_close(unpacked, q, 2e-4);
    }

    assert_invalid_l3d(unpack_quat_s3([0, 0, 0, 0, 0, 0, 4, 0]));
    assert_invalid_l3d(unpack_quat_s3([0, 0, 0, 0, 0, 0, 0xFF, 0xFF]));

    let max = i16::MAX.to_le_bytes();
    assert_invalid_l3d(unpack_quat_s3([max[0], max[1], max[0], max[1], 0, 0, 3, 0]));
    assert_invalid_l3d(unpack_quat_s3([
        max[0], max[1], max[0], max[1], max[0], max[1], 3, 0,
    ]));

    let min = i16::MIN.to_le_bytes();
    assert_invalid_l3d(unpack_quat_s3([min[0], min[1], 0, 0, 0, 0, 3, 0]));
}

#[test]
fn encode_and_decode_sim0_roundtrips_clips_tangents_events_and_u64_timestamps() {
    let bundle = sample_bundle();
    let encoded = encode_sim0(&bundle);
    let decoded = decode_sim0(&encoded).expect("decode_sim0");

    assert_eq!(decoded.sim_fingerprint, bundle.sim_fingerprint);
    assert_eq!(decoded.sim, bundle.sim);
    assert_eq!(decoded.skins, bundle.skins);
    assert_eq!(decoded.morph_count, bundle.morph_count);
    assert_eq!(decoded.default_morph_weights, bundle.default_morph_weights);
    assert_eq!(decoded.clips.len(), bundle.clips.len());

    let dc = &decoded.clips[0];
    let bc = &bundle.clips[0];
    assert_eq!(dc.name, bc.name);
    assert_eq!(dc.duration_us, bc.duration_us);
    assert_eq!(dc.events, bc.events);
    assert_eq!(dc.tracks.len(), bc.tracks.len());

    for (dt, bt) in dc.tracks.iter().zip(&bc.tracks) {
        assert_eq!(dt.joint, bt.joint);
        assert_eq!(dt.interp, bt.interp);
        assert_eq!(dt.times_us, bt.times_us);
        assert_eq!(dt.tangents, bt.tangents);
        match (&dt.values, &bt.values) {
            (RawTrackKind3d::Rotation(a), RawTrackKind3d::Rotation(b)) => {
                assert_eq!(a.len(), b.len());
                for (&qa, &qb) in a.iter().zip(b.iter()) {
                    assert_quat_close(qa, qb, 2e-4);
                }
            }
            (a, b) => assert_eq!(a, b),
        }
    }

    let mut empty_ts_bundle = bundle.clone();
    empty_ts_bundle.clips[0].tracks[0].times_us.clear();
    empty_ts_bundle.clips[0].tracks[0].values = RawTrackKind3d::Translation(vec![]);
    let empty_dec = decode_sim0(&encode_sim0(&empty_ts_bundle)).expect("empty times");
    assert!(empty_dec.clips[0].tracks[0].times_us.is_empty());

    let mut delta_ts_bundle = bundle.clone();
    delta_ts_bundle.clips[0].tracks[1].times_us = vec![0, 5_000];
    let delta_enc = encode_sim0(&delta_ts_bundle);
    assert_eq!(encoded.len() - delta_enc.len(), 4);

    let mut trailing = encoded.clone();
    trailing.push(0);
    assert_invalid_l3d(decode_sim0(&trailing));
    assert_invalid_l3d(decode_sim0(&encoded[..encoded.len() - 1]));
}

#[test]
fn l3d2_sim_bundle_decode_verifies_sim_sha256_and_skips_render_chunks() {
    let bundle = sample_bundle();
    let sim_raw = encode_sim0(&bundle);
    let large_render = vec![0x5Au8; 4 * 1024 * 1024];
    let chunks = [
        L3d2ChunkSpec {
            tag: *b"SIM0",
            codec: ChunkCodec::Raw,
            align_log2: 4,
            flags: 0,
            raw: &sim_raw,
        },
        L3d2ChunkSpec {
            tag: *b"TEXD",
            codec: ChunkCodec::Raw,
            align_log2: 4,
            flags: 0,
            raw: &large_render,
        },
    ];
    let mut container =
        write_l3d2_container(&header_for(bundle.sim_fingerprint), &chunks).expect("write l3d2");

    let decoded = L3dSimBundle::decode(&container).expect("L3dSimBundle::decode");
    assert_eq!(decoded.sim_fingerprint, bundle.sim_fingerprint);
    assert_eq!(decoded.sim, bundle.sim);
    assert_eq!(decoded.morph_count, bundle.morph_count);
    assert_eq!(decoded.default_morph_weights, bundle.default_morph_weights);

    let (fp, sim) = ModelAsset3d::decode_l3d_sim(&container).expect("decode_l3d_sim");
    assert_eq!(fp, bundle.sim_fingerprint);
    assert_eq!(sim, bundle.sim);

    let sim_off = u32::from_le_bytes(
        container[L3D2_HEADER_LEN + 8..L3D2_HEADER_LEN + 12]
            .try_into()
            .unwrap(),
    ) as usize;
    let tex_off = u32::from_le_bytes(
        container[L3D2_HEADER_LEN + 32 + 8..L3D2_HEADER_LEN + 32 + 12]
            .try_into()
            .unwrap(),
    ) as usize;

    container[tex_off] ^= 0xFF;
    let decoded_with_dirty_render =
        L3dSimBundle::decode(&container).expect("render chunk not hashed on sim decode");
    assert_eq!(
        decoded_with_dirty_render.sim_fingerprint,
        bundle.sim_fingerprint
    );
    let (fp2, sim2) = ModelAsset3d::decode_l3d_sim(&container)
        .expect("render chunk not hashed on decode_l3d_sim");
    assert_eq!(fp2, bundle.sim_fingerprint);
    assert_eq!(sim2, bundle.sim);

    container[sim_off] ^= 0x01;
    assert!(matches!(
        L3dSimBundle::decode(&container),
        Err(Asset3dError::InvalidL3d("checksum"))
    ));
    assert!(matches!(
        ModelAsset3d::decode_l3d_sim(&container),
        Err(Asset3dError::InvalidL3d("checksum"))
    ));
}

#[test]
fn l3d2_sim_decode_rejects_wrong_order_compressed_sim0_or_missing_chunks() {
    let sim_raw = encode_sim0(&sample_bundle());
    let h = header_for([0xAB; 32]);

    let wrong_order = write_l3d2_container(
        &h,
        &[
            L3d2ChunkSpec {
                tag: *b"META",
                codec: ChunkCodec::Raw,
                align_log2: 4,
                flags: 0,
                raw: b"meta",
            },
            L3d2ChunkSpec {
                tag: *b"SIM0",
                codec: ChunkCodec::Raw,
                align_log2: 4,
                flags: 0,
                raw: &sim_raw,
            },
        ],
    )
    .expect("wrong_order");
    assert_invalid_l3d(L3dSimBundle::decode(&wrong_order));
    assert_invalid_l3d(ModelAsset3d::decode_l3d_sim(&wrong_order));

    let deflated_sim = write_l3d2_container(
        &h,
        &[L3d2ChunkSpec {
            tag: *b"SIM0",
            codec: ChunkCodec::Deflate,
            align_log2: 4,
            flags: 0,
            raw: &sim_raw,
        }],
    )
    .expect("deflated_sim");
    assert_invalid_l3d(L3dSimBundle::decode(&deflated_sim));
    assert_invalid_l3d(ModelAsset3d::decode_l3d_sim(&deflated_sim));

    let empty = write_l3d2_container(&h, &[]).expect("empty");
    assert_invalid_l3d(L3dSimBundle::decode(&empty));
    assert_invalid_l3d(ModelAsset3d::decode_l3d_sim(&empty));
}

#[test]
fn l3d2_sim_decode_rejects_mismatched_header_sim_fingerprint() {
    let bundle = sample_bundle();
    let sim_raw = encode_sim0(&bundle);
    let container = write_l3d2_container(
        &header_for([0x99; 32]),
        &[L3d2ChunkSpec {
            tag: *b"SIM0",
            codec: ChunkCodec::Raw,
            align_log2: 4,
            flags: 0,
            raw: &sim_raw,
        }],
    )
    .expect("mismatched fingerprint container");
    assert!(matches!(
        L3dSimBundle::decode(&container),
        Err(Asset3dError::InvalidL3d("sim fingerprint"))
    ));
    assert!(matches!(
        ModelAsset3d::decode_l3d_sim(&container),
        Err(Asset3dError::InvalidL3d("sim fingerprint"))
    ));
}

#[test]
fn l3d_sim_bundle_decode_falls_back_to_l3d1() {
    let mut bin = Vec::new();
    for w in [0u32, 0, 0, 0x3F80_0000, 0, 0, 0, 0x3F80_0000, 0] {
        bin.extend_from_slice(&w.to_le_bytes());
    }
    let glb = pack_glb(
        json!({
            "asset": { "version": "2.0" },
            "scene": 0,
            "scenes": [{ "nodes": [0] }],
            "nodes": [{ "name": "box-convex", "mesh": 0 }],
            "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 } }] }],
            "bufferViews": [{ "buffer": 0, "byteOffset": 0, "byteLength": 36 }],
            "accessors": [{ "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" }]
        }),
        &bin,
    );
    let (model, _) = ModelAsset3d::from_glb_bytes(&glb).expect("from_glb");
    let l3d1 = model.encode_l3d();
    let bundle = L3dSimBundle::decode(&l3d1).expect("L3D1 fallback");
    assert_eq!(bundle.sim_fingerprint, model.fingerprint);
    assert_eq!(bundle.sim, model.sim);
    assert_eq!(bundle.skins, model.skins);
    assert_eq!(bundle.clips, model.clips);
    assert_eq!(bundle.morph_count, 0);
    assert!(bundle.default_morph_weights.is_empty());
}
