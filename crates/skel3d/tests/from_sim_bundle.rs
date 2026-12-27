use assets3d::{
    AuthoredForward, JointAsset3d, L3dSimBundle, MAX_MORPH_TARGETS, ModelAsset3d, ModelSimData,
    MorphTargetAsset3d, RawClipAsset3d, RawEvent3d, RawInterp3d, RawTrack3d, RawTrackKind3d,
    SkinBindAsset3d, Socket3d, SubmeshAsset3d, decode_sim0, encode_sim0,
};
use fixed::{Aabb3, Affine3, Angle, Fx, QuatFx, Vec3Fx};
use game::StateHasher;
use skel3d::{Bone3dId, Skel3dError, SkeletonData3d};

fn sample_model(joints: Vec<JointAsset3d>, socket_bone: u16, track_joint: u16) -> ModelAsset3d {
    let root_rot = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(90));
    let root_transform = Affine3::from_trs(
        Vec3Fx::new(Fx::ONE, Fx::ZERO, Fx::ZERO),
        root_rot,
        Vec3Fx::ONE,
    );
    let sim = ModelSimData {
        authored_forward: AuthoredForward::NegZ,
        bounds: Aabb3::from_center_half_extents(Vec3Fx::ZERO, Vec3Fx::ONE),
        sockets: vec![
            Socket3d {
                name: "hand_grip".into(),
                bone: Some(socket_bone),
                local_pos: Vec3Fx::new(Fx::ZERO, Fx::ratio(1, 4), Fx::ratio(-1, 2)),
                local_rot: QuatFx::IDENTITY,
            },
            Socket3d {
                name: "origin_pin".into(),
                bone: None,
                local_pos: Vec3Fx::Y,
                local_rot: root_rot,
            },
        ],
        equipment_sets: Vec::new(),
        submesh_groups: vec![0],
        colliders: Vec::new(),
    };
    let skin = SkinBindAsset3d {
        name: "hero_rig".into(),
        joints,
        root_transform,
    };
    let clip = RawClipAsset3d {
        name: "swing".into(),
        duration_us: 200_000,
        tracks: vec![
            RawTrack3d {
                joint: track_joint,
                interp: RawInterp3d::Linear,
                times_us: vec![0, 100_000],
                values: RawTrackKind3d::Translation(vec![Vec3Fx::ZERO, Vec3Fx::Y]),
                tangents: None,
            },
            RawTrack3d {
                joint: track_joint,
                interp: RawInterp3d::Step,
                times_us: vec![0, 100_000],
                values: RawTrackKind3d::Rotation(vec![QuatFx::IDENTITY, root_rot]),
                tangents: None,
            },
            RawTrack3d {
                joint: track_joint,
                interp: RawInterp3d::Linear,
                times_us: vec![0],
                values: RawTrackKind3d::Weights {
                    targets: 2,
                    values: vec![Fx::ZERO, Fx::ONE],
                },
                tangents: None,
            },
        ],
        events: vec![
            RawEvent3d {
                time_us: 25_000,
                name: "whoosh".into(),
            },
            RawEvent3d {
                time_us: 120_000,
                name: "whoosh".into(),
            },
            RawEvent3d {
                time_us: 150_000,
                name: "impact".into(),
            },
        ],
    };
    let dummy_target = |name: &str| MorphTargetAsset3d {
        name: name.into(),
        pos_deltas: Vec::new(),
        normal_deltas: Vec::new(),
        tangent_deltas: Vec::new(),
    };
    let submesh = SubmeshAsset3d {
        name: "body".into(),
        part_order: Some(0),
        group: 0,
        material: None,
        skin: Some(0),
        bone_palette: vec![0, 1, 2],
        vertices: Vec::new(),
        indices: Vec::new(),
        morph_targets: vec![dummy_target("blink"), dummy_target("smile")],
        default_morph_weights: vec![Fx::ratio(1, 4), Fx::ratio(3, 4)],
    };
    ModelAsset3d {
        fingerprint: [0x5A; 32],
        sim,
        submeshes: vec![submesh],
        materials: Vec::new(),
        textures: Vec::new(),
        skins: vec![skin],
        clips: vec![clip],
    }
}

fn bundle_from_model(model: &ModelAsset3d) -> L3dSimBundle {
    L3dSimBundle {
        sim_fingerprint: model.fingerprint,
        sim: model.sim.clone(),
        skins: model.skins.clone(),
        clips: model.clips.clone(),
        morph_count: 2,
        default_morph_weights: vec![Fx::ratio(1, 4), Fx::ratio(3, 4)],
    }
}

fn joint(name: &str, parent: Option<u16>, y: i32) -> JointAsset3d {
    let pos = Vec3Fx::new(Fx::ZERO, Fx::from_int(y), Fx::ZERO);
    JointAsset3d {
        name: name.into(),
        parent,
        rest_pos: pos,
        rest_rot: QuatFx::IDENTITY,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::from_trs(pos.neg(), QuatFx::IDENTITY, Vec3Fx::ONE),
    }
}

fn hash_skel(s: &SkeletonData3d) -> fixed::StateHash {
    let mut h = StateHasher::new();
    s.hash_into(&mut h);
    h.finish()
}

#[test]
fn from_sim_matches_from_model_for_presorted_and_unsorted_joints() {
    let presorted_joints = vec![
        joint("root", None, 0),
        joint("upper", Some(0), 1),
        joint("lower", Some(1), 2),
    ];
    let presorted_model = sample_model(presorted_joints, 2, 1);
    let presorted_bundle = bundle_from_model(&presorted_model);
    let expected_pre = SkeletonData3d::from_model(&presorted_model).expect("from_model presorted");
    let actual_pre = SkeletonData3d::from_sim(&presorted_bundle).expect("from_sim presorted");
    assert_eq!(actual_pre, expected_pre);
    assert_eq!(hash_skel(&actual_pre), hash_skel(&expected_pre));
    assert_eq!(actual_pre.name(), "hero_rig");
    assert_eq!(actual_pre.socket("hand_grip").and_then(|s| s.bone), Some(2));
    assert_eq!(actual_pre.mapped_bone(1), Some(Bone3dId(1)));
    assert_eq!(actual_pre.morph_count(), 2);
    assert_eq!(
        actual_pre.default_morph_weights(),
        &[Fx::ratio(1, 4), Fx::ratio(3, 4)]
    );
    assert!(actual_pre.event_id("whoosh").is_some());
    assert!(actual_pre.event_id("impact").is_some());

    let unsorted_joints = vec![
        joint("lower", Some(1), 2),
        joint("upper", Some(2), 1),
        joint("root", None, 0),
    ];
    let unsorted_model = sample_model(unsorted_joints, 0, 1);
    let unsorted_bundle = bundle_from_model(&unsorted_model);
    let expected_un = SkeletonData3d::from_model(&unsorted_model).expect("from_model unsorted");
    let actual_un = SkeletonData3d::from_sim(&unsorted_bundle).expect("from_sim unsorted");
    assert_eq!(actual_un, expected_un);
    assert_eq!(hash_skel(&actual_un), hash_skel(&expected_un));
    assert_eq!(actual_un.bones()[0].name, "root");
    assert_eq!(actual_un.bones()[1].name, "upper");
    assert_eq!(actual_un.bones()[2].name, "lower");
    assert_eq!(actual_un.socket("hand_grip").and_then(|s| s.bone), Some(2));
    assert_eq!(actual_un.mapped_bone(0), Some(Bone3dId(2)));
    assert_eq!(actual_un.mapped_bone(1), Some(Bone3dId(1)));
    assert_eq!(actual_un.mapped_bone(2), Some(Bone3dId(0)));

    let decoded_sim0 = decode_sim0(&encode_sim0(&presorted_bundle)).expect("sim0 round-trip");
    let sim0_skel = SkeletonData3d::from_sim(&decoded_sim0).expect("from_sim decoded sim0");
    assert_eq!(sim0_skel.bones(), expected_pre.bones());
    assert_eq!(sim0_skel.sockets(), expected_pre.sockets());
    assert_eq!(
        sim0_skel.default_morph_weights(),
        expected_pre.default_morph_weights()
    );
    assert_eq!(
        sim0_skel.event_id("whoosh"),
        expected_pre.event_id("whoosh")
    );
    assert_eq!(
        sim0_skel.event_id("impact"),
        expected_pre.event_id("impact")
    );
    assert_eq!(sim0_skel.clips().len(), expected_pre.clips().len());

    let mut padded = presorted_bundle;
    padded.default_morph_weights = vec![Fx::ratio(1, 2)];
    let padded_skel = SkeletonData3d::from_sim(&padded).expect("from_sim padded morph defaults");
    assert_eq!(
        padded_skel.default_morph_weights(),
        &[Fx::ratio(1, 2), Fx::ZERO]
    );
}

#[test]
fn from_sim_rejects_cyclic_oob_self_parent_no_skin_and_excess_morphs() {
    let base = sample_model(vec![joint("root", None, 0)], 0, 0);
    let make = |joints: Vec<JointAsset3d>| L3dSimBundle {
        sim_fingerprint: base.fingerprint,
        sim: base.sim.clone(),
        skins: vec![SkinBindAsset3d {
            name: "bad".into(),
            joints,
            root_transform: Affine3::IDENTITY,
        }],
        clips: Vec::new(),
        morph_count: 0,
        default_morph_weights: Vec::new(),
    };

    assert_eq!(
        SkeletonData3d::from_sim(&make(vec![joint("a", Some(1), 0), joint("b", Some(0), 1),])),
        Err(Skel3dError::InvalidBoneTree)
    );
    assert_eq!(
        SkeletonData3d::from_sim(&make(vec![
            joint("root", None, 0),
            joint("a", Some(2), 1),
            joint("b", Some(1), 2),
        ])),
        Err(Skel3dError::InvalidBoneTree)
    );
    assert_eq!(
        SkeletonData3d::from_sim(&make(vec![joint("self", Some(0), 0)])),
        Err(Skel3dError::InvalidBoneTree)
    );
    assert_eq!(
        SkeletonData3d::from_sim(&make(vec![
            joint("root", None, 0),
            joint("oob", Some(5), 1),
        ])),
        Err(Skel3dError::InvalidBoneTree)
    );

    let mut no_skin = make(Vec::new());
    no_skin.skins.clear();
    assert_eq!(SkeletonData3d::from_sim(&no_skin), Err(Skel3dError::NoSkin));

    let mut too_many_morphs = make(vec![joint("root", None, 0)]);
    too_many_morphs.morph_count = (MAX_MORPH_TARGETS + 1) as u16;
    assert_eq!(
        SkeletonData3d::from_sim(&too_many_morphs),
        Err(Skel3dError::InvalidMorphCount {
            count: MAX_MORPH_TARGETS + 1,
        })
    );
}
