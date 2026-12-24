use assets3d::{
    Asset3dError, AuthoredForward, ImportDiagnostics, RawInterp3d, RawTrackKind3d,
    extract_skins_and_clips, extract_skins_and_clips_with_diagnostics, parse_and_validate_glb,
};
use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx};
use serde_json::json;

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

fn push_words(bin: &mut Vec<u8>, words: &[u32]) {
    for w in words {
        bin.extend_from_slice(&w.to_le_bytes());
    }
}

#[test]
fn skins_and_clips_take_the_forward_turn_with_the_mesh() {
    let mut bin = Vec::new();
    // 0: times [0.0, 1.0] (8 bytes @ 0)
    push_words(&mut bin, &[0, 0x3F80_0000]);
    // 1: translation [(0,0,0), (1,2,3)] (24 bytes @ 8)
    push_words(&mut bin, &[0, 0, 0, 0x3F80_0000, 0x4000_0000, 0x4040_0000]);
    // 2: rotation [identity, +90 deg around +X = (sin45=0.70710677, 0, 0, cos45=0.70710677)] (32 bytes @ 32)
    push_words(
        &mut bin,
        &[0, 0, 0, 0x3F80_0000, 0x3F35_04F3, 0, 0, 0x3F35_04F3],
    );
    // 3: IBM0 = translate(-1, -1, -2), IBM1 = translate(-1, -3, -2) (128 bytes @ 64)
    push_words(
        &mut bin,
        &[
            0x3F80_0000,
            0,
            0,
            0,
            0,
            0x3F80_0000,
            0,
            0,
            0,
            0,
            0x3F80_0000,
            0,
            0xBF80_0000,
            0xBF80_0000,
            0xC000_0000,
            0x3F80_0000,
            0x3F80_0000,
            0,
            0,
            0,
            0,
            0x3F80_0000,
            0,
            0,
            0,
            0,
            0x3F80_0000,
            0,
            0xBF80_0000,
            0xC040_0000,
            0xC000_0000,
            0x3F80_0000,
        ],
    );

    let glb = pack_glb(
        json!({
            "asset": { "version": "2.0" },
            "scene": 0,
            "scenes": [{ "nodes": [0] }],
            "nodes": [
                { "name": "wrapper", "translation": [0, 1, 0], "children": [1] },
                { "name": "j0", "translation": [1, 0, 2], "children": [2] },
                { "name": "j1", "translation": [0, 2, 0] }
            ],
            "skins": [{ "name": "arm", "joints": [1, 2], "inverseBindMatrices": 3 }],
            "animations": [{
                "name": "swing",
                "samplers": [
                    { "input": 0, "interpolation": "LINEAR", "output": 1 },
                    { "input": 0, "interpolation": "LINEAR", "output": 2 }
                ],
                "channels": [
                    { "sampler": 0, "target": { "node": 2, "path": "translation" } },
                    { "sampler": 1, "target": { "node": 2, "path": "rotation" } }
                ]
            }],
            "bufferViews": [
                { "buffer": 0, "byteOffset": 0, "byteLength": 8 },
                { "buffer": 0, "byteOffset": 8, "byteLength": 24 },
                { "buffer": 0, "byteOffset": 32, "byteLength": 32 },
                { "buffer": 0, "byteOffset": 64, "byteLength": 128 }
            ],
            "accessors": [
                { "bufferView": 0, "componentType": 5126, "count": 2, "type": "SCALAR" },
                { "bufferView": 1, "componentType": 5126, "count": 2, "type": "VEC3" },
                { "bufferView": 2, "componentType": 5126, "count": 2, "type": "VEC4" },
                { "bufferView": 3, "componentType": 5126, "count": 2, "type": "MAT4" }
            ]
        }),
        &bin,
    );

    let parsed = parse_and_validate_glb(&glb).unwrap();
    let (skins, clips) = extract_skins_and_clips(&parsed, AuthoredForward::PosZ).unwrap();
    assert_eq!(skins.len(), 1);
    let j0 = Affine3::from_trs(
        skins[0].joints[0].rest_pos,
        skins[0].joints[0].rest_rot,
        skins[0].joints[0].rest_scale,
    );
    let j1 = Affine3::from_trs(
        skins[0].joints[1].rest_pos,
        skins[0].joints[1].rest_rot,
        skins[0].joints[1].rest_scale,
    );
    let w1 = skins[0].root_transform.then(j0).then(j1);
    assert_eq!(
        w1.translation,
        Vec3Fx::new(Fx::from_int(-1), Fx::from_int(3), Fx::from_int(-2))
    );
    assert_eq!(w1.then(skins[0].joints[1].inverse_bind), Affine3::IDENTITY);

    assert_eq!(clips.len(), 1);
    assert_eq!(clips[0].duration_us, 1_000_000);
    assert_eq!(clips[0].tracks.len(), 2);
    match &clips[0].tracks[0].values {
        RawTrackKind3d::Translation(v) => {
            assert_eq!(
                v[1],
                Vec3Fx::new(Fx::from_int(-1), Fx::from_int(2), Fx::from_int(-3))
            );
        }
        other => panic!("expected Translation, got {other:?}"),
    }
    match &clips[0].tracks[1].values {
        RawTrackKind3d::Rotation(r) => {
            let expected = QuatFx::from_axis_angle(
                Vec3Fx::new(Fx::from_int(-1), Fx::ZERO, Fx::ZERO),
                Angle::QUARTER_TURN,
            );
            let dot = r[1].dot_q30(expected);
            assert!(dot > (QuatFx::ONE_Q30 as i64) - 1024, "dot={dot}");
        }
        other => panic!("expected Rotation, got {other:?}"),
    }
}

#[test]
fn clip_samplers_decode_all_interpolations() {
    let mut bin = Vec::new();
    // 0: times [0.0, 0.1, 0.5] (12 bytes @ 0)
    push_words(&mut bin, &[0, 0x3DCC_CCCD, 0x3F00_0000]);
    // 1: STEP translation (36 bytes @ 12)
    push_words(&mut bin, &[0, 0, 0, 0x3F80_0000, 0, 0, 0, 0x3F80_0000, 0]);
    // 2: CUBICSPLINE translation (3 * 3 VEC3 = 108 bytes @ 48)
    for k in 0..9 {
        let v = if k == 4 { 0x4000_0000 } else { 0 };
        push_words(&mut bin, &[v, 0, 0]);
    }
    // 3: LINEAR weights for 2 targets * 3 keys = 6 SCALAR u16 normalized (12 bytes @ 156)
    for w in [0u16, 65535, 32768, 0, 65535, 32768] {
        bin.extend_from_slice(&w.to_le_bytes());
    }

    let glb = pack_glb(
        json!({
            "asset": { "version": "2.0" },
            "nodes": [{ "name": "j0" }, { "name": "orphan" }],
            "skins": [{ "joints": [0] }],
            "animations": [{
                "name": "all",
                "samplers": [
                    { "input": 0, "interpolation": "STEP", "output": 1 },
                    { "input": 0, "interpolation": "CUBICSPLINE", "output": 2 },
                    { "input": 0, "interpolation": "LINEAR", "output": 3 }
                ],
                "channels": [
                    { "sampler": 0, "target": { "node": 0, "path": "translation" } },
                    { "sampler": 1, "target": { "node": 0, "path": "scale" } },
                    { "sampler": 2, "target": { "node": 0, "path": "weights" } },
                    { "sampler": 0, "target": { "node": 1, "path": "translation" } }
                ]
            }],
            "bufferViews": [
                { "buffer": 0, "byteOffset": 0, "byteLength": 12 },
                { "buffer": 0, "byteOffset": 12, "byteLength": 36 },
                { "buffer": 0, "byteOffset": 48, "byteLength": 108 },
                { "buffer": 0, "byteOffset": 156, "byteLength": 12 }
            ],
            "accessors": [
                { "bufferView": 0, "componentType": 5126, "count": 3, "type": "SCALAR" },
                { "bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC3" },
                { "bufferView": 2, "componentType": 5126, "count": 9, "type": "VEC3" },
                { "bufferView": 3, "componentType": 5123, "normalized": true, "count": 6, "type": "SCALAR" }
            ]
        }),
        &bin,
    );
    let parsed = parse_and_validate_glb(&glb).unwrap();
    let mut diag = ImportDiagnostics::default();
    let (_, clips) =
        extract_skins_and_clips_with_diagnostics(&parsed, AuthoredForward::NegZ, &mut diag)
            .unwrap();
    assert_eq!(clips[0].tracks.len(), 3);
    assert_eq!(diag.skipped_channels.len(), 1);
    assert_eq!(clips[0].tracks[0].interp, RawInterp3d::Step);
    assert_eq!(clips[0].tracks[0].times_us, vec![0, 100_000, 500_000]);
    assert_eq!(clips[0].tracks[1].interp, RawInterp3d::CubicSpline);
    assert!(clips[0].tracks[1].tangents.is_some());
    assert_eq!(clips[0].tracks[2].interp, RawInterp3d::Linear);
    match &clips[0].tracks[2].values {
        RawTrackKind3d::Weights { targets, values } => {
            assert_eq!(*targets, 2);
            assert_eq!(values.len(), 6);
            assert_eq!(values[1], Fx::ONE);
        }
        other => panic!("expected Weights, got {other:?}"),
    }
}

#[test]
fn clip_errors_name_the_problem() {
    let mut bad_time_bin = Vec::new();
    push_words(&mut bad_time_bin, &[0x3F00_0000, 0x3F00_0000]);
    push_words(&mut bad_time_bin, &[0, 0, 0, 0, 0, 0]);
    let bad_time = pack_glb(
        json!({
            "asset": { "version": "2.0" },
            "nodes": [{ "name": "j0" }],
            "skins": [{ "joints": [0] }],
            "animations": [{
                "samplers": [{ "input": 0, "output": 1 }],
                "channels": [{ "sampler": 0, "target": { "node": 0, "path": "translation" } }]
            }],
            "bufferViews": [
                { "buffer": 0, "byteOffset": 0, "byteLength": 8 },
                { "buffer": 0, "byteOffset": 8, "byteLength": 24 }
            ],
            "accessors": [
                { "bufferView": 0, "componentType": 5126, "count": 2, "type": "SCALAR" },
                { "bufferView": 1, "componentType": 5126, "count": 2, "type": "VEC3" }
            ]
        }),
        &bad_time_bin,
    );
    assert!(matches!(
        extract_skins_and_clips(
            &parse_and_validate_glb(&bad_time).unwrap(),
            AuthoredForward::PosZ
        ),
        Err(Asset3dError::NonIncreasingKeyTimes)
    ));

    let mut short_out_bin = Vec::new();
    push_words(&mut short_out_bin, &[0, 0x3F80_0000]);
    push_words(&mut short_out_bin, &[0, 0, 0]);
    let short_out = pack_glb(
        json!({
            "asset": { "version": "2.0" },
            "nodes": [{ "name": "j0" }],
            "skins": [{ "joints": [0] }],
            "animations": [{
                "samplers": [{ "input": 0, "output": 1 }],
                "channels": [{ "sampler": 0, "target": { "node": 0, "path": "translation" } }]
            }],
            "bufferViews": [
                { "buffer": 0, "byteOffset": 0, "byteLength": 8 },
                { "buffer": 0, "byteOffset": 8, "byteLength": 12 }
            ],
            "accessors": [
                { "bufferView": 0, "componentType": 5126, "count": 2, "type": "SCALAR" },
                { "bufferView": 1, "componentType": 5126, "count": 1, "type": "VEC3" }
            ]
        }),
        &short_out_bin,
    );
    assert!(matches!(
        extract_skins_and_clips(
            &parse_and_validate_glb(&short_out).unwrap(),
            AuthoredForward::PosZ
        ),
        Err(Asset3dError::AnimOutputCountMismatch)
    ));

    let dup_joint = pack_glb(
        json!({
            "asset": { "version": "2.0" },
            "nodes": [{ "name": "j0" }],
            "skins": [{ "joints": [0, 0] }]
        }),
        &[],
    );
    assert!(matches!(
        extract_skins_and_clips(
            &parse_and_validate_glb(&dup_joint).unwrap(),
            AuthoredForward::PosZ
        ),
        Err(Asset3dError::DuplicateJoint { node: 0 })
    ));
}
