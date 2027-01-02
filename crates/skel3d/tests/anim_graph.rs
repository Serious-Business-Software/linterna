use assets3d::{RawClipAsset3d, RawEvent3d, RawInterp3d, RawTrack3d, RawTrackKind3d};
use fixed::{Affine3, Angle, Fx, QuatFx, Vec2Fx, Vec3Fx};
use game::StateHasher;
use skel3d::{
    AnimCondition3d, AnimGraph3d, AnimGraphState3d, AnimNodeId, AnimParams3d, AnimSource3d,
    AnimState3d, AnimStateDef3d, AnimTransition3d, BlendPoint1d, BlendPoint2d, BlendSpace1d,
    BlendSpace2d, Bone3dId, BoneData3d, Clip3dId, LayerBlend3d, Param3dId, RootMotionConfig3d,
    SkeletonData3d, SyncEventMode3d, Trigger3dId,
};

fn graph_rig() -> SkeletonData3d {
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
    let rig = SkeletonData3d::new(bones).expect("rig");
    let mk_loco = |name: &str, dur_us: u64, dx: Fx, dz: Fx, leg_deg: i32| RawClipAsset3d {
        name: name.into(),
        duration_us: dur_us,
        tracks: vec![
            RawTrack3d {
                joint: 0,
                interp: RawInterp3d::Linear,
                times_us: vec![0, dur_us],
                values: RawTrackKind3d::Translation(vec![
                    Vec3Fx::ZERO,
                    Vec3Fx::new(dx, Fx::ZERO, dz),
                ]),
                tangents: None,
            },
            RawTrack3d {
                joint: 1,
                interp: RawInterp3d::Linear,
                times_us: vec![0, dur_us / 2, dur_us],
                values: RawTrackKind3d::Rotation(vec![
                    QuatFx::from_axis_angle(Vec3Fx::X, Angle::from_degrees(leg_deg)),
                    QuatFx::from_axis_angle(Vec3Fx::X, Angle::from_degrees(-leg_deg)),
                    QuatFx::from_axis_angle(Vec3Fx::X, Angle::from_degrees(leg_deg)),
                ]),
                tangents: None,
            },
        ],
        events: vec![
            RawEvent3d {
                time_us: 0,
                name: "left_foot".into(),
            },
            RawEvent3d {
                time_us: dur_us / 2,
                name: "right_foot".into(),
            },
        ],
    };
    let jump = RawClipAsset3d {
        name: "jump".into(),
        duration_us: 250_000,
        tracks: vec![RawTrack3d {
            joint: 0,
            interp: RawInterp3d::Linear,
            times_us: vec![0, 125_000, 250_000],
            values: RawTrackKind3d::Translation(vec![
                Vec3Fx::ZERO,
                Vec3Fx::new(Fx::ZERO, Fx::ONE, Fx::ZERO),
                Vec3Fx::ZERO,
            ]),
            tangents: None,
        }],
        events: vec![],
    };
    let wave = RawClipAsset3d {
        name: "wave".into(),
        duration_us: 500_000,
        tracks: vec![RawTrack3d {
            joint: 2,
            interp: RawInterp3d::Linear,
            times_us: vec![0, 500_000],
            values: RawTrackKind3d::Translation(vec![
                Vec3Fx::new(Fx::ZERO, Fx::from_int(2), Fx::ZERO),
                Vec3Fx::new(Fx::ZERO, Fx::from_int(2), Fx::ZERO),
            ]),
            tangents: None,
        }],
        events: vec![],
    };
    rig.with_clips(vec![
        mk_loco("idle", 1_000_000, Fx::ZERO, Fx::ZERO, 0),
        mk_loco("walk_f", 1_000_000, Fx::ZERO, Fx::from_int(-1), 25),
        mk_loco("run_f", 600_000, Fx::ZERO, Fx::from_int(-2), 50),
        mk_loco("strafe_r", 800_000, Fx::ONE, Fx::ZERO, 20),
        mk_loco("strafe_l", 800_000, Fx::from_int(-1), Fx::ZERO, 20),
        jump,
        wave,
    ])
    .expect("clips")
}

#[test]
fn anim_graph_runtime_transitions_crossfades_root_motion_and_layers() {
    let rig = graph_rig();
    let markers = vec![
        rig.event_id("left_foot").unwrap(),
        rig.event_id("right_foot").unwrap(),
    ];
    let (speed_p, strafe_p, fwd_p, jump_t) =
        (Param3dId(0), Param3dId(1), Param3dId(2), Trigger3dId(0));

    let graph = AnimGraph3d {
        params: vec!["speed".into(), "strafe".into(), "forward".into()],
        triggers: vec!["jump".into()],
        states: vec![
            AnimStateDef3d {
                name: "idle".into(),
                source: AnimSource3d::Clip {
                    clip: Clip3dId(0),
                    looped: true,
                    speed: Fx::ONE,
                },
            },
            AnimStateDef3d {
                name: "loco_1d".into(),
                source: AnimSource3d::Blend1d {
                    space: BlendSpace1d::new([
                        BlendPoint1d::new(Clip3dId(1), Fx::ONE),
                        BlendPoint1d::new(Clip3dId(2), Fx::from_int(3)),
                    ])
                    .unwrap(),
                    param: speed_p,
                    markers: markers.clone(),
                },
            },
            AnimStateDef3d {
                name: "loco_2d".into(),
                source: AnimSource3d::Blend2d {
                    space: BlendSpace2d::new([
                        BlendPoint2d::new(Clip3dId(0), Vec2Fx::ZERO),
                        BlendPoint2d::new(Clip3dId(1), Vec2Fx::new(Fx::ZERO, Fx::ONE)),
                        BlendPoint2d::new(Clip3dId(3), Vec2Fx::new(Fx::ONE, Fx::ZERO)),
                        BlendPoint2d::new(Clip3dId(4), Vec2Fx::new(Fx::from_int(-1), Fx::ZERO)),
                    ])
                    .unwrap(),
                    param_x: strafe_p,
                    param_y: fwd_p,
                    markers,
                },
            },
            AnimStateDef3d {
                name: "jump".into(),
                source: AnimSource3d::Clip {
                    clip: Clip3dId(5),
                    looped: false,
                    speed: Fx::ONE,
                },
            },
        ],
        transitions: vec![
            AnimTransition3d {
                from: AnimNodeId(0),
                to: AnimNodeId(1),
                condition: AnimCondition3d::Greater {
                    param: speed_p,
                    value: Fx::ratio(1, 10),
                },
                mix_ticks: 6,
                sync_phase: false,
            },
            AnimTransition3d {
                from: AnimNodeId(1),
                to: AnimNodeId(2),
                condition: AnimCondition3d::All(vec![
                    AnimCondition3d::AtLeast {
                        param: strafe_p,
                        value: Fx::ratio(1, 2),
                    },
                    AnimCondition3d::AfterTicks(10),
                ]),
                mix_ticks: 4,
                sync_phase: true,
            },
            AnimTransition3d {
                from: AnimNodeId(2),
                to: AnimNodeId(3),
                condition: AnimCondition3d::Trigger(jump_t),
                mix_ticks: 3,
                sync_phase: false,
            },
            AnimTransition3d {
                from: AnimNodeId(3),
                to: AnimNodeId(0),
                condition: AnimCondition3d::ClipFinished,
                mix_ticks: 4,
                sync_phase: false,
            },
        ],
        initial: AnimNodeId(0),
        root_motion: Some(RootMotionConfig3d::horizontal(Bone3dId(0))),
        event_mode: SyncEventMode3d::Leader,
    };

    let ctrl = graph.compile(&rig).expect("compile");
    let mut state = ctrl.start();
    let mut params = AnimParams3d::new(&graph);
    let mut events = Vec::new();

    // Idle produces zero horizontal root motion.
    let rm0 = state.step(&ctrl, &rig, &mut params, 60, &mut events);
    assert_eq!(state.state(), AnimNodeId(0));
    assert_eq!(rm0.delta_pos, Vec3Fx::ZERO);

    // Raise speed -> transitions to loco_1d with 6-tick crossfade and forward (-Z) root motion.
    params.set(speed_p, Fx::from_int(2));
    let mut total_z = Fx::ZERO;
    for _ in 0..16 {
        let rm = state.step(&ctrl, &rig, &mut params, 60, &mut events);
        total_z = total_z.add_sat(rm.delta_pos.z);
    }
    assert_eq!(state.state(), AnimNodeId(1));
    assert!(
        total_z < Fx::ratio(-1, 5),
        "expected forward root motion, got {total_z:?}"
    );
    let pose_1d = state.evaluate(&ctrl, &rig, &params);
    assert_eq!(
        pose_1d.local[0].pos.z,
        Fx::ZERO,
        "root motion stripped from pelvis"
    );

    // Strafe right after >= 10 ticks -> transitions to loco_2d (phase-synced) and moves +X.
    params.set(strafe_p, Fx::ONE);
    params.set(fwd_p, Fx::ZERO);
    let mut total_x = Fx::ZERO;
    for _ in 0..12 {
        let rm = state.step(&ctrl, &rig, &mut params, 60, &mut events);
        total_x = total_x.add_sat(rm.delta_pos.x);
    }
    assert_eq!(state.state(), AnimNodeId(2));
    assert!(
        total_x > Fx::ratio(1, 10),
        "expected +X strafe root motion, got {total_x:?}"
    );

    // Fire jump trigger and release speed -> one-shot jump completes via ClipFinished back to idle.
    params.set(speed_p, Fx::ZERO);
    params.fire(jump_t);
    state.step(&ctrl, &rig, &mut params, 60, &mut events);
    assert_eq!(state.state(), AnimNodeId(3));
    for _ in 0..20 {
        state.step(&ctrl, &rig, &mut params, 60, &mut events);
    }
    assert_eq!(
        state.state(),
        AnimNodeId(0),
        "ClipFinished should return to idle and remain there"
    );
    assert_eq!(
        state.history().len(),
        4,
        "ai::MachineState records all 4 transitions"
    );

    // Compose an existing bone-masked additive AnimState3d layer on top of the graph pose.
    let mut pose = state.evaluate(&ctrl, &rig, &params);
    let mut overlay = AnimState3d::new();
    overlay.set_track_bones(1, [Bone3dId(2)]);
    overlay.set_layer_blend(1, LayerBlend3d::Additive, Fx::ratio(1, 2));
    overlay.play(1, Clip3dId(6), true);
    overlay.step(&rig, 60, &mut events);
    overlay.apply_onto(&rig, &mut pose);
    assert_eq!(pose.local[2].pos.y, Fx::ONE);

    // Serde + hash parity.
    let saved = serde_json::to_vec(&state).expect("serialize runtime");
    let loaded: AnimGraphState3d = serde_json::from_slice(&saved).expect("deserialize");
    let (mut h1, mut h2) = (StateHasher::new(), StateHasher::new());
    state.hash_into(&mut h1);
    loaded.hash_into(&mut h2);
    assert_eq!(h1.finish(), h2.finish());
}
