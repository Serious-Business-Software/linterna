use assets3d::{RawClipAsset3d, RawEvent3d, RawInterp3d, RawTrack3d, RawTrackKind3d};
use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx};
use game::StateHasher;
use skel3d::{AnimState3d, Bone3dId, BoneData3d, LayerBlend3d, SkeletonData3d};

fn antipodal_wrist_fixture() -> SkeletonData3d {
    let rig = SkeletonData3d::new(vec![
        BoneData3d {
            name: "shoulder".into(),
            parent: None,
            rest_pos: Vec3Fx::ZERO,
            rest_rot: QuatFx::IDENTITY,
            rest_scale: Vec3Fx::ONE,
            inverse_bind: Affine3::IDENTITY,
        },
        BoneData3d {
            name: "wrist".into(),
            parent: Some(Bone3dId(0)),
            rest_pos: Vec3Fx::ZERO,
            rest_rot: QuatFx::IDENTITY,
            rest_scale: Vec3Fx::ONE,
            inverse_bind: Affine3::IDENTITY,
        },
    ])
    .expect("valid rig");

    let q_a = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(170));
    let q_b = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(-170));
    let q_add = QuatFx::from_axis_angle(Vec3Fx::X, Angle::from_degrees(30));

    let clip = |name: &str, rot: QuatFx, ev: Vec<RawEvent3d>| RawClipAsset3d {
        name: name.into(),
        duration_us: 200_000,
        tracks: vec![RawTrack3d {
            joint: 1,
            interp: RawInterp3d::Linear,
            times_us: vec![0, 200_000],
            values: RawTrackKind3d::Rotation(vec![rot, rot]),
            tangents: None,
        }],
        events: ev,
    };

    rig.with_clips(vec![
        clip("pose_a", q_a, vec![]),
        clip(
            "pose_b",
            q_b,
            vec![RawEvent3d {
                time_us: 50_000,
                name: String::from("footstep"),
            }],
        ),
        clip("add_x", q_add, vec![]),
    ])
    .expect("valid clips")
}

#[test]
fn anim_mix_crossfades_and_layers_without_hemisphere_pop() {
    let rig = antipodal_wrist_fixture();
    let footstep = rig.event_id("footstep").expect("footstep id");
    let mut state = AnimState3d::new();
    state.play(0, 0, true);
    state.crossfade(0, 1, 10, true);
    state.set_layer_blend(1, LayerBlend3d::Additive, Fx::ratio(1, 2));
    state.play(1, 2, true);

    let mut events = Vec::new();
    for _ in 0..10 {
        state.step(&rig, 60, &mut events);
        let pose = state.evaluate(&rig);
        let norm_sq: i128 = pose.local[1]
            .rot
            .components_q30()
            .iter()
            .map(|&c| (c as i128).pow(2))
            .sum();
        assert!((norm_sq - (1i128 << 60)).abs() < (1i128 << 36));
        let deg_from_neg_z = pose.local[1]
            .rot
            .angle_between(QuatFx::from_axis_angle(Vec3Fx::Y, Angle::HALF_TURN))
            .to_degrees_fx();
        assert!(
            deg_from_neg_z <= Fx::from_int(35),
            "shortest-arc blend popped away from antipodal arc: {deg_from_neg_z:?}"
        );
    }
    assert_eq!(
        events.iter().filter(|e| e.event == footstep).count(),
        1,
        "footstep should fire once across 10 ticks at 60 Hz"
    );
    assert_eq!(rig.event_name(footstep), Some("footstep"));

    let json = serde_json::to_vec(&state).expect("serialize");
    let decoded: AnimState3d = serde_json::from_slice(&json).expect("deserialize");
    let (mut h1, mut h2) = (StateHasher::new(), StateHasher::new());
    state.hash_into(&mut h1);
    decoded.hash_into(&mut h2);
    assert_eq!(h1.finish(), h2.finish());
}
