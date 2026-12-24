use assets3d::{RawClipAsset3d, RawEvent3d, Socket3d};
use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx};
use game::d3::Pose3d;
use skel3d::{AnimState3d, BoneData3d, Skeleton3d, SkeletonData3d};

fn single_bone_rig() -> SkeletonData3d {
    SkeletonData3d::new(vec![BoneData3d {
        name: "root".into(),
        parent: None,
        rest_pos: Vec3Fx::ZERO,
        rest_rot: QuatFx::IDENTITY,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    }])
    .expect("rig")
}

#[test]
fn socket_world_pose_includes_root_transform_rotation() {
    let rot90 = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(90));
    let rig = single_bone_rig()
        .with_root_transform(Affine3::from_trs(Vec3Fx::ZERO, rot90, Vec3Fx::ONE))
        .with_sockets(vec![Socket3d {
            name: "grip".into(),
            bone: Some(0),
            local_pos: Vec3Fx::new(Fx::from_int(1), Fx::ZERO, Fx::ZERO),
            local_rot: QuatFx::IDENTITY,
        }]);
    let skel = Skeleton3d::new();
    let pose = skel
        .socket_world_pose(&rig, Pose3d::default(), "grip")
        .expect("socket");
    let expected_fwd = rot90.rotate(Vec3Fx::X);
    let actual_fwd = pose.rot.rotate(Vec3Fx::X);
    assert!(
        (actual_fwd.x.0 - expected_fwd.x.0).abs() <= 4
            && (actual_fwd.y.0 - expected_fwd.y.0).abs() <= 4
            && (actual_fwd.z.0 - expected_fwd.z.0).abs() <= 4,
        "socket orientation ignored root_transform rotation: got {actual_fwd:?}, expected {expected_fwd:?}"
    );
}

#[test]
fn loop_wrap_emits_pre_wrap_events_before_post_wrap_events() {
    let rig = single_bone_rig()
        .with_clips(vec![RawClipAsset3d {
            name: "step".into(),
            duration_us: 100_000,
            tracks: Vec::new(),
            events: vec![
                RawEvent3d {
                    time_us: 2_000,
                    name: "early".into(),
                },
                RawEvent3d {
                    time_us: 90_000,
                    name: "late".into(),
                },
            ],
        }])
        .expect("clips");
    let mut anim = AnimState3d::new();
    anim.play(0, rig.clip_id("step").unwrap(), true);
    let mut evs = Vec::new();
    anim.step(&rig, 25, &mut evs);
    assert_eq!(
        evs.iter().map(|e| e.time_us).collect::<Vec<_>>(),
        vec![2_000]
    );
    evs.clear();
    anim.step(&rig, 25, &mut evs);
    assert!(evs.is_empty());
    anim.step(&rig, 25, &mut evs);
    assert_eq!(
        evs.iter().map(|e| e.time_us).collect::<Vec<_>>(),
        vec![90_000, 2_000],
        "wrap step must fire ending-cycle event before new-cycle event"
    );
}
