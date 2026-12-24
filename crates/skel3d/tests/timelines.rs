use assets3d::{
    RawClipAsset3d, RawEvent3d, RawInterp3d, RawTangentData3d, RawTangents3d, RawTrack3d,
    RawTrackKind3d,
};
use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx};
use game::StateHasher;
use skel3d::{Bone3dId, BoneData3d, ClipData3d, Event3dId, SkeletonData3d};

fn swing_and_blink_fixture() -> (SkeletonData3d, ClipData3d) {
    let rig = SkeletonData3d::new(vec![
        BoneData3d {
            name: "root".into(),
            parent: None,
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
    ])
    .expect("valid rig")
    .with_morph_defaults(vec![Fx::ZERO, Fx::ZERO])
    .expect("morph defaults")
    .with_clips(vec![RawClipAsset3d {
        name: "swing".into(),
        duration_us: 1_000_000,
        tracks: vec![
            RawTrack3d {
                joint: 1,
                interp: RawInterp3d::Linear,
                times_us: vec![0, 1_000_000],
                values: RawTrackKind3d::Rotation(vec![
                    QuatFx::IDENTITY,
                    QuatFx::from_axis_angle(Vec3Fx::Y, Angle::QUARTER_TURN),
                ]),
                tangents: None,
            },
            RawTrack3d {
                joint: 1,
                interp: RawInterp3d::Step,
                times_us: vec![0, 500_000],
                values: RawTrackKind3d::Scale(vec![Vec3Fx::ONE, Vec3Fx::splat(Fx::from_int(2))]),
                tangents: None,
            },
            RawTrack3d {
                joint: 0,
                interp: RawInterp3d::CubicSpline,
                times_us: vec![0, 1_000_000],
                values: RawTrackKind3d::Translation(vec![Vec3Fx::ZERO, Vec3Fx::X]),
                tangents: Some(RawTangents3d {
                    in_tangent: RawTangentData3d::Vec3(vec![Vec3Fx::ZERO, Vec3Fx::ZERO]),
                    out_tangent: RawTangentData3d::Vec3(vec![Vec3Fx::ZERO, Vec3Fx::ZERO]),
                }),
            },
            RawTrack3d {
                joint: 0,
                interp: RawInterp3d::Linear,
                times_us: vec![0, 1_000_000],
                values: RawTrackKind3d::Weights {
                    targets: 2,
                    values: vec![Fx::ZERO, Fx::ZERO, Fx::ONE, Fx::ratio(1, 2)],
                },
                tangents: None,
            },
        ],
        events: vec![
            RawEvent3d {
                time_us: 750_000,
                name: "swing_end".into(),
            },
            RawEvent3d {
                time_us: 250_000,
                name: "swing_hit".into(),
            },
        ],
    }])
    .expect("valid clips");

    let cid = rig.clip_id("swing").expect("clip id");
    let clip = rig.clip(cid).expect("clip").clone();
    (rig, clip)
}

#[test]
fn trs_and_morph_timelines_sample_step_linear_and_cubic_exactly() {
    let (rig, clip) = swing_and_blink_fixture();
    let mut bones = rig.rest_local_trs();
    let mut morphs = vec![Fx::ZERO; rig.morph_count()];

    clip.sample(500_000, &mut bones, &mut morphs);
    let expected = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(45));
    assert!(
        bones[1].rot.angle_between(expected).to_degrees_fx().abs() <= Fx::ratio(1, 20),
        "mid rotation mismatch: {:?}",
        bones[1].rot
    );
    assert_eq!(morphs[0], Fx::ratio(1, 2));
    assert_eq!(morphs[1], Fx::ratio(1, 4));
    assert_eq!(
        bones[0].pos,
        Vec3Fx::new(Fx::ratio(1, 2), Fx::ZERO, Fx::ZERO)
    );
    assert_eq!(bones[1].scale, Vec3Fx::splat(Fx::from_int(2)));

    clip.sample(499_999, &mut bones, &mut morphs);
    assert_eq!(bones[1].scale, Vec3Fx::ONE);

    clip.sample(2_000_000, &mut bones, &mut morphs);
    assert_eq!(bones[0].pos, Vec3Fx::X);
    assert_eq!(morphs[0], Fx::ONE);

    assert_eq!(rig.event_id("swing_hit"), Some(Event3dId(0)));
    assert_eq!(rig.event_name(Event3dId(1)), Some("swing_end"));
    assert_eq!(clip.events[0].time_us, 250_000);
    assert_eq!(clip.events[1].time_us, 750_000);

    let json = serde_json::to_vec(&rig).expect("serialize");
    let decoded: SkeletonData3d = serde_json::from_slice(&json).expect("deserialize");
    let mut h1 = StateHasher::new();
    rig.hash_into(&mut h1);
    let mut h2 = StateHasher::new();
    decoded.hash_into(&mut h2);
    assert_eq!(h1.finish(), h2.finish());
}
