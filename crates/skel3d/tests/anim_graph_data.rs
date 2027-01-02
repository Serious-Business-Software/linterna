use assets3d::{RawClipAsset3d, RawInterp3d, RawTrack3d, RawTrackKind3d};
use fixed::{Affine3, Fx, QuatFx, Vec2Fx, Vec3Fx};
use skel3d::{
    AnimCondition3d, AnimGraph3d, AnimNodeId, AnimParams3d, AnimSource3d, AnimStateDef3d,
    AnimTransition3d, BlendPoint1d, BlendPoint2d, BlendSpace1d, BlendSpace2d, Bone3dId, BoneData3d,
    Clip3dId, Param3dId, RootMotionConfig3d, SkeletonData3d, SyncEventMode3d, Trigger3dId,
};

fn simple_rig() -> SkeletonData3d {
    let rig = SkeletonData3d::new(vec![BoneData3d {
        name: "pelvis".into(),
        parent: None,
        rest_pos: Vec3Fx::ZERO,
        rest_rot: QuatFx::IDENTITY,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    }])
    .expect("rig");
    let mk = |name: &str| RawClipAsset3d {
        name: name.into(),
        duration_us: 1_000_000,
        tracks: vec![RawTrack3d {
            joint: 0,
            interp: RawInterp3d::Linear,
            times_us: vec![0, 1_000_000],
            values: RawTrackKind3d::Translation(vec![Vec3Fx::ZERO, Vec3Fx::ZERO]),
            tangents: None,
        }],
        events: vec![],
    };
    rig.with_clips(vec![mk("idle"), mk("walk"), mk("run"), mk("strafe")])
        .expect("clips")
}

#[test]
fn anim_graph_plain_data_round_trips_and_compiles_with_ai_machine() {
    let rig = simple_rig();
    let speed = Param3dId(0);
    let strafe = Param3dId(1);
    let jump = Trigger3dId(0);
    let graph = AnimGraph3d {
        params: vec!["speed".into(), "strafe".into()],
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
                    param: speed,
                    markers: vec![],
                },
            },
            AnimStateDef3d {
                name: "loco_2d".into(),
                source: AnimSource3d::Blend2d {
                    space: BlendSpace2d::new([
                        BlendPoint2d::new(Clip3dId(0), Vec2Fx::ZERO),
                        BlendPoint2d::new(Clip3dId(1), Vec2Fx::new(Fx::ZERO, Fx::ONE)),
                        BlendPoint2d::new(Clip3dId(3), Vec2Fx::new(Fx::ONE, Fx::ZERO)),
                    ])
                    .unwrap(),
                    param_x: strafe,
                    param_y: speed,
                    markers: vec![],
                },
            },
        ],
        transitions: vec![
            AnimTransition3d {
                from: AnimNodeId(0),
                to: AnimNodeId(1),
                condition: AnimCondition3d::Greater {
                    param: speed,
                    value: Fx::ratio(1, 10),
                },
                mix_ticks: 6,
                sync_phase: false,
            },
            AnimTransition3d {
                from: AnimNodeId(1),
                to: AnimNodeId(2),
                condition: AnimCondition3d::Any(vec![
                    AnimCondition3d::Trigger(jump),
                    AnimCondition3d::AtLeast {
                        param: strafe,
                        value: Fx::ratio(1, 2),
                    },
                ]),
                mix_ticks: 4,
                sync_phase: true,
            },
        ],
        initial: AnimNodeId(0),
        root_motion: Some(RootMotionConfig3d::horizontal(Bone3dId(0))),
        event_mode: SyncEventMode3d::Leader,
    };

    let json = serde_json::to_string(&graph).expect("serialize");
    let decoded: AnimGraph3d = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(decoded, graph);
    assert_eq!(decoded.state_id("loco_2d"), Some(AnimNodeId(2)));
    assert_eq!(decoded.param_id("strafe"), Some(strafe));
    assert_eq!(decoded.trigger_id("jump"), Some(jump));

    let ctrl = decoded.compile(&rig).expect("compile graph");
    assert_eq!(ctrl.graph(), &decoded);

    let mut params = AnimParams3d::new(&decoded);
    assert_eq!(params.get(speed), Fx::ZERO);
    assert_eq!(ctrl.next_state(AnimNodeId(0), &params, 0, false), None);
    params.set(speed, Fx::from_int(2));
    assert_eq!(params.get(speed), Fx::from_int(2));
    assert_eq!(
        ctrl.next_state(AnimNodeId(0), &params, 0, false),
        Some(AnimNodeId(1))
    );
    params.fire(jump);
    assert_eq!(
        ctrl.next_state(AnimNodeId(1), &params, 0, false),
        Some(AnimNodeId(2))
    );
    params.clear_triggers();
    assert_eq!(ctrl.next_state(AnimNodeId(1), &params, 0, false), None);
}

#[test]
fn anim_graph_compile_rejects_bad_references() {
    let rig = simple_rig();
    let bad_clip = AnimGraph3d {
        params: vec![],
        triggers: vec![],
        states: vec![AnimStateDef3d {
            name: "bad".into(),
            source: AnimSource3d::Clip {
                clip: Clip3dId(42),
                looped: true,
                speed: Fx::ONE,
            },
        }],
        transitions: vec![],
        initial: AnimNodeId(0),
        root_motion: None,
        event_mode: SyncEventMode3d::Leader,
    };
    assert!(bad_clip.compile(&rig).is_err());

    let bad_param = AnimGraph3d {
        params: vec![],
        triggers: vec![],
        states: vec![AnimStateDef3d {
            name: "idle".into(),
            source: AnimSource3d::Clip {
                clip: Clip3dId(0),
                looped: true,
                speed: Fx::ONE,
            },
        }],
        transitions: vec![AnimTransition3d {
            from: AnimNodeId(0),
            to: AnimNodeId(0),
            condition: AnimCondition3d::Greater {
                param: Param3dId(3),
                value: Fx::ZERO,
            },
            mix_ticks: 0,
            sync_phase: false,
        }],
        initial: AnimNodeId(0),
        root_motion: None,
        event_mode: SyncEventMode3d::Leader,
    };
    assert!(bad_param.compile(&rig).is_err());
}
