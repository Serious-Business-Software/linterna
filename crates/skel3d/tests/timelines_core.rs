use assets3d::{RawClipAsset3d, RawEvent3d, RawInterp3d, RawTrack3d, RawTrackKind3d};
use fixed::{Angle, Fx, QuatFx, Vec3Fx};
use game::StateHasher;
use skel3d::{Bone3dId, BoneTrs3d, ClipData3d, Event3dId};

#[test]
fn clip_data3d_samples_step_linear_and_sorts_events() {
    let raw = RawClipAsset3d {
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
                interp: RawInterp3d::Linear,
                times_us: vec![0, 1_000_000],
                values: RawTrackKind3d::Translation(vec![Vec3Fx::ZERO, Vec3Fx::X]),
                tangents: None,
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
                name: "end".into(),
            },
            RawEvent3d {
                time_us: 250_000,
                name: "hit".into(),
            },
        ],
    };
    let mut names = Vec::new();
    let clip = ClipData3d::from_raw(&raw, &|j| (j < 2).then_some(Bone3dId(j)), &mut |n| {
        let id = Event3dId(names.len() as u16);
        names.push(n.to_owned());
        id
    })
    .expect("valid clip");

    let mut bones = vec![
        BoneTrs3d {
            pos: Vec3Fx::ZERO,
            rot: QuatFx::IDENTITY,
            scale: Vec3Fx::ONE,
        };
        2
    ];
    let mut morphs = vec![Fx::ZERO; 2];
    clip.sample(500_000, &mut bones, &mut morphs);
    let expected = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(45));
    assert!(bones[1].rot.angle_between(expected).to_degrees_fx().abs() <= Fx::ratio(1, 20));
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
    assert_eq!(names, vec!["hit", "end"]);
    assert_eq!(clip.events[0].time_us, 250_000);
    assert_eq!(clip.events[1].time_us, 750_000);

    let json = serde_json::to_vec(&clip).expect("serialize");
    let decoded: ClipData3d = serde_json::from_slice(&json).expect("deserialize");
    let (mut h1, mut h2) = (StateHasher::new(), StateHasher::new());
    clip.hash_into(&mut h1);
    decoded.hash_into(&mut h2);
    assert_eq!(h1.finish(), h2.finish());
}
