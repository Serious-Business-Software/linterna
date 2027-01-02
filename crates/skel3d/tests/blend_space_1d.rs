use assets3d::{RawClipAsset3d, RawInterp3d, RawTrack3d, RawTrackKind3d};
use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx};
use skel3d::{
    AnimState3d, BlendPoint1d, BlendSpace1d, Bone3dId, BoneData3d, Clip3dId, LayerBlend3d,
    Pose3dEval, Skel3dError, SkeletonData3d,
};

fn biped_rig() -> SkeletonData3d {
    let bones = vec![
        BoneData3d {
            name: "pelvis".into(),
            parent: None,
            rest_pos: Vec3Fx::ZERO,
            rest_rot: QuatFx::IDENTITY,
            rest_scale: Vec3Fx::ONE,
            inverse_bind: Affine3::IDENTITY,
        },
        BoneData3d {
            name: "leg".into(),
            parent: Some(Bone3dId(0)),
            rest_pos: Vec3Fx::ZERO,
            rest_rot: QuatFx::IDENTITY,
            rest_scale: Vec3Fx::ONE,
            inverse_bind: Affine3::IDENTITY,
        },
        BoneData3d {
            name: "arm".into(),
            parent: Some(Bone3dId(0)),
            rest_pos: Vec3Fx::ZERO,
            rest_rot: QuatFx::IDENTITY,
            rest_scale: Vec3Fx::ONE,
            inverse_bind: Affine3::IDENTITY,
        },
    ];
    let rig = SkeletonData3d::new(bones)
        .expect("rig")
        .with_morph_defaults(vec![Fx::ZERO])
        .expect("morphs");

    let clip = |name: &str, leg_y: Fx, leg_deg: i32, morph: Fx| RawClipAsset3d {
        name: name.into(),
        duration_us: 1_000_000,
        tracks: vec![
            RawTrack3d {
                joint: 1,
                interp: RawInterp3d::Linear,
                times_us: vec![0, 1_000_000],
                values: RawTrackKind3d::Translation(vec![
                    Vec3Fx::new(Fx::ZERO, leg_y, Fx::ZERO),
                    Vec3Fx::new(Fx::ZERO, leg_y, Fx::ZERO),
                ]),
                tangents: None,
            },
            RawTrack3d {
                joint: 1,
                interp: RawInterp3d::Linear,
                times_us: vec![0, 1_000_000],
                values: RawTrackKind3d::Rotation(vec![
                    QuatFx::from_axis_angle(Vec3Fx::X, Angle::from_degrees(leg_deg)),
                    QuatFx::from_axis_angle(Vec3Fx::X, Angle::from_degrees(leg_deg)),
                ]),
                tangents: None,
            },
            RawTrack3d {
                joint: 0,
                interp: RawInterp3d::Linear,
                times_us: vec![0, 1_000_000],
                values: RawTrackKind3d::Weights {
                    targets: 1,
                    values: vec![morph, morph],
                },
                tangents: None,
            },
        ],
        events: vec![],
    };

    let arm_clip = RawClipAsset3d {
        name: "wave".into(),
        duration_us: 1_000_000,
        tracks: vec![RawTrack3d {
            joint: 2,
            interp: RawInterp3d::Linear,
            times_us: vec![0, 1_000_000],
            values: RawTrackKind3d::Translation(vec![
                Vec3Fx::new(Fx::ZERO, Fx::from_int(2), Fx::ZERO),
                Vec3Fx::new(Fx::ZERO, Fx::from_int(2), Fx::ZERO),
            ]),
            tangents: None,
        }],
        events: vec![],
    };

    rig.with_clips(vec![
        clip("idle", Fx::ZERO, 0, Fx::ZERO),
        clip("walk", Fx::from_int(2), 30, Fx::ratio(1, 2)),
        clip("run", Fx::from_int(6), 90, Fx::ONE),
        clip("antipodal_a", Fx::ZERO, 170, Fx::ZERO),
        clip("antipodal_b", Fx::ZERO, -170, Fx::ZERO),
        arm_clip,
    ])
    .expect("clips")
}

#[test]
fn blend_1d_validates_inputs_and_sorts_points() {
    assert!(matches!(
        BlendSpace1d::new([]),
        Err(Skel3dError::InvalidBlendSpace { .. })
    ));
    assert!(matches!(
        BlendSpace1d::new([
            BlendPoint1d::new(Clip3dId(0), Fx::ONE),
            BlendPoint1d::new(Clip3dId(1), Fx::ONE),
        ]),
        Err(Skel3dError::InvalidBlendSpace { .. })
    ));
    assert!(matches!(
        BlendSpace1d::new([BlendPoint1d::new(Clip3dId(0), Fx::ZERO).with_speed(Fx::from_int(-1))]),
        Err(Skel3dError::InvalidBlendSpace { .. })
    ));

    // Unsorted input is canonically sorted ascending by position.
    let space = BlendSpace1d::new([
        BlendPoint1d::new(Clip3dId(2), Fx::from_int(6)),
        BlendPoint1d::new(Clip3dId(0), Fx::ZERO),
        BlendPoint1d::new(Clip3dId(1), Fx::from_int(2)),
    ])
    .expect("valid 1D space");
    let positions: Vec<Fx> = space.points().iter().map(|p| p.position).collect();
    assert_eq!(positions, vec![Fx::ZERO, Fx::from_int(2), Fx::from_int(6)]);
}

#[test]
fn blend_1d_computes_exact_weights_and_blends_idle_walk_run() {
    let rig = biped_rig();
    let space = BlendSpace1d::new([
        BlendPoint1d::new(Clip3dId(0), Fx::ZERO),
        BlendPoint1d::new(Clip3dId(1), Fx::from_int(2)),
        BlendPoint1d::new(Clip3dId(2), Fx::from_int(6)),
    ])
    .expect("space");

    // Below minimum clamps to idle.
    let below = space.weights(Fx::from_int(-3));
    assert_eq!(below.len(), 1);
    assert_eq!(below[0].clip, Clip3dId(0));
    assert_eq!(below[0].weight, Fx::ONE);

    // Above maximum clamps to run.
    let above = space.weights(Fx::from_int(12));
    assert_eq!(above.len(), 1);
    assert_eq!(above[0].clip, Clip3dId(2));
    assert_eq!(above[0].weight, Fx::ONE);

    // Midpoint between walk (2) and run (6) is speed 4 -> 50% walk, 50% run.
    let mid = space.weights(Fx::from_int(4));
    assert_eq!(mid.len(), 2);
    assert_eq!(mid[0].clip, Clip3dId(1));
    assert_eq!(mid[1].clip, Clip3dId(2));
    assert_eq!(mid[0].weight, Fx::ratio(1, 2));
    assert_eq!(mid[1].weight, Fx::ratio(1, 2));
    assert_eq!(mid[0].weight.add_sat(mid[1].weight), Fx::ONE);

    // Sweep speed monotonically: leg height, angle and morph weight increase smoothly.
    let mut prev_y = Fx::from_int(-1);
    let mut prev_deg = Fx::from_int(-1);
    let mut prev_morph = Fx::from_int(-1);
    for step in 0..=24 {
        let speed = Fx::ratio(step, 4);
        let weights = space.weights(speed);
        let sum: i32 = weights.iter().map(|s| s.weight.0).sum();
        assert_eq!(sum, Fx::ONE.0, "weights must sum to Fx::ONE at {speed:?}");

        let pose = space.sample_at_phase(&rig, speed, Fx::ZERO);
        let y = pose.local[1].pos.y;
        let deg = pose.local[1]
            .rot
            .angle_between(QuatFx::IDENTITY)
            .to_degrees_fx();
        let morph = pose.morphs[0];
        assert!(
            y >= prev_y,
            "y regressed at speed {speed:?}: {y:?} < {prev_y:?}"
        );
        assert!(
            deg >= prev_deg.sub_sat(Fx::ratio(1, 10)),
            "angle regressed at speed {speed:?}: {deg:?} < {prev_deg:?}"
        );
        assert!(
            morph >= prev_morph,
            "morph regressed at speed {speed:?}: {morph:?} < {prev_morph:?}"
        );
        prev_y = y;
        prev_deg = deg;
        prev_morph = morph;
    }

    // Exact midpoint pose check: walk (y=2, 30 deg, morph=0.5) + run (y=6, 90 deg, morph=1.0).
    let mid_pose = space.sample_at_phase(&rig, Fx::from_int(4), Fx::ZERO);
    assert_eq!(mid_pose.local[1].pos.y, Fx::from_int(4));
    let mid_deg = mid_pose.local[1]
        .rot
        .angle_between(QuatFx::IDENTITY)
        .to_degrees_fx();
    assert!(
        (mid_deg - Fx::from_int(60)).abs() <= Fx::ratio(1, 4),
        "expected ~60 deg, got {mid_deg:?}"
    );
    assert_eq!(mid_pose.morphs[0], Fx::ratio(3, 4));
}

#[test]
fn blend_1d_avoids_antipodal_pop_composes_layers_and_round_trips_serde() {
    let rig = biped_rig();
    let space = BlendSpace1d::new([
        BlendPoint1d::new(Clip3dId(3), Fx::ZERO),
        BlendPoint1d::new(Clip3dId(4), Fx::ONE),
    ])
    .expect("antipodal space");

    let pose = space.sample_at_phase(&rig, Fx::ratio(1, 2), Fx::ZERO);
    let target = QuatFx::from_axis_angle(Vec3Fx::X, Angle::HALF_TURN);
    let err = pose.local[1].rot.angle_between(target).to_degrees_fx();
    assert!(
        err <= Fx::from_int(2),
        "shortest-arc blend between +170 and -170 should pass through 180, err={err:?}"
    );

    // Weighted multi-pose blend helper checks normalization and identity.
    let p_idle = space.sample_at_phase(&rig, Fx::ZERO, Fx::ZERO);
    let p_mid = Pose3dEval::blend_weighted(&rig, &[(&p_idle, Fx::ONE)]);
    assert_eq!(p_mid.local[1].rot, p_idle.local[1].rot);

    // Existing AnimState3d layers, bone masks and additive blend compose directly onto a blended pose.
    let loco = BlendSpace1d::new([
        BlendPoint1d::new(Clip3dId(0), Fx::ZERO),
        BlendPoint1d::new(Clip3dId(2), Fx::from_int(6)),
    ])
    .expect("loco");
    let mut composed = loco.sample_at_phase(&rig, Fx::from_int(3), Fx::ZERO);
    let leg_before = composed.local[1];

    let mut overlay = AnimState3d::new();
    overlay.set_track_bones(1, [Bone3dId(2)]);
    overlay.set_layer_blend(1, LayerBlend3d::Additive, Fx::ratio(1, 2));
    overlay.play(1, Clip3dId(5), true);
    let mut events = Vec::new();
    overlay.step(&rig, 60, &mut events);
    overlay.apply_onto(&rig, &mut composed);

    assert_eq!(
        composed.local[1], leg_before,
        "bone mask leaves leg untouched"
    );
    assert_eq!(
        composed.local[2].pos.y,
        Fx::ONE,
        "half-weight additive wave lifts arm by 1.0"
    );

    // Serde round-trip rejects invalid JSON and preserves valid spaces.
    let json = serde_json::to_string(&loco).expect("serialize");
    let decoded: BlendSpace1d = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(decoded, loco);

    let bad = r#"{"points":[]}"#;
    assert!(serde_json::from_str::<BlendSpace1d>(bad).is_err());
}
