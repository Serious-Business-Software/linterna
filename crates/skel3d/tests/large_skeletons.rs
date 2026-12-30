//! Skeletons of more than 64 bones load, move and are joined exactly like small ones, and small ones as they always were.

use assets3d::{
    AuthoredForward, JointAsset3d, L3dSimBundle, ModelSimData, RawClipAsset3d, RawInterp3d,
    RawTrack3d, RawTrackKind3d, SkinBindAsset3d, decode_sim0, encode_sim0,
};
use fixed::{Aabb3, Affine3, Angle, Fx, QuatFx, StateHash, Vec3Fx};
use game::StateHasher;
use skel3d::{
    Bone3dId, BoneData3d, LookAtIk3d, MAX_BONES_3D, Pose3dEval, Skel3dError, Skeleton3d,
    SkeletonData3d, TwoBoneIk3d,
};

/// A row of bones that winds a little.
fn bone(i: usize) -> BoneData3d {
    let turn = Angle::from_degrees(i as i32 % 7 - 3);
    BoneData3d {
        name: format!("b{i}"),
        parent: i.checked_sub(1).map(|p| Bone3dId(p as u16)),
        rest_pos: Vec3Fx::new(
            Fx(1000 + i as i32 * 37),
            Fx(30_000),
            Fx(-500 * (i as i32 % 5)),
        ),
        rest_rot: QuatFx::from_axis_angle(Vec3Fx::Z, turn),
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    }
}

fn row(bones: usize) -> SkeletonData3d {
    SkeletonData3d::new((0..bones).map(bone).collect()).unwrap()
}

/// The same from the bytes of a pack, with a clip that turns every bone.
fn packed_row(bones: usize) -> SkeletonData3d {
    let joint = |b: BoneData3d| JointAsset3d {
        name: b.name,
        parent: b.parent.map(|p| p.0),
        rest_pos: b.rest_pos,
        rest_rot: b.rest_rot,
        rest_scale: b.rest_scale,
        inverse_bind: b.inverse_bind,
    };
    let track = |joint: usize| {
        let to = QuatFx::from_axis_angle(Vec3Fx::X, Angle::from_degrees(joint as i32 % 5 + 1));
        RawTrack3d {
            joint: joint as u16,
            interp: RawInterp3d::Linear,
            times_us: vec![0, 500_000],
            values: RawTrackKind3d::Rotation(vec![QuatFx::IDENTITY, to]),
            tangents: None,
        }
    };
    let bundle = L3dSimBundle {
        sim_fingerprint: [5; 32],
        sim: ModelSimData {
            authored_forward: AuthoredForward::NegZ,
            bounds: Aabb3::default(),
            sockets: Vec::new(),
            equipment_sets: Vec::new(),
            submesh_groups: Vec::new(),
            colliders: Vec::new(),
        },
        skins: vec![SkinBindAsset3d {
            name: "row".into(),
            joints: (0..bones).map(|i| joint(bone(i))).collect(),
            root_transform: Affine3::IDENTITY,
        }],
        clips: vec![RawClipAsset3d {
            name: "curl".into(),
            duration_us: 500_000,
            tracks: (0..bones).map(track).collect(),
            events: Vec::new(),
        }],
        morph_count: 0,
        default_morph_weights: Vec::new(),
    };
    SkeletonData3d::from_sim(&decode_sim0(&encode_sim0(&bundle)).unwrap()).unwrap()
}

fn hash_matrices(h: &mut StateHasher, all: &[Affine3]) {
    for v in all
        .iter()
        .flat_map(|m| [m.cols[0], m.cols[1], m.cols[2], m.translation])
    {
        [v.x, v.y, v.z].into_iter().for_each(|v| h.write_fx(v));
    }
}

/// Bends the row in the middle to reach three quarters of the way to where its end is, and turns the end aside.
fn reach(rig: &SkeletonData3d, pose: &mut Pose3dEval, [upper, lower, end]: [u16; 3]) -> Vec3Fx {
    let target_local = pose.world_pos(Bone3dId(end)).scale_sat(Fx::ratio(3, 4));
    let ik = TwoBoneIk3d {
        upper: Bone3dId(upper),
        lower: Bone3dId(lower),
        effector: Bone3dId(end),
        target_local,
        pole_local: Vec3Fx::X,
        weight: Fx::ONE,
    };
    pose.apply_two_bone_ik(rig, &ik);
    let look = LookAtIk3d {
        bone: Bone3dId(end),
        target_local: Vec3Fx::X,
        max_angle: Angle::from_degrees(60),
        weight: Fx::ONE,
    };
    pose.apply_look_at_ik(rig, &look);
    target_local
}

/// Where every bone is, worked out from the root down in one pass.
fn all_places(rig: &SkeletonData3d, pose: &Pose3dEval) -> Vec<Affine3> {
    let mut all: Vec<Affine3> = Vec::new();
    for (l, b) in pose.local.iter().zip(rig.bones()) {
        let own = Affine3::from_trs(l.pos, l.rot, l.scale);
        let over = b
            .parent
            .map_or(Affine3::IDENTITY, |p| all[usize::from(p.0)]);
        all.push(over.then(own));
    }
    all
}

#[test]
fn a_row_of_64_bones_moves_as_it_did_when_64_was_the_limit() {
    let rig = row(64);
    let mut pose = rig.setup_pose_eval();
    reach(&rig, &mut pose, [20, 40, 63]);
    let end = pose.world_pos(Bone3dId(63));
    let mut body = Skeleton3d::new();
    body.set_pose_override(Some(pose));
    body.anim.set_track_mask(2, 0xF0F0);
    let mut h = StateHasher::new();
    rig.hash_into(&mut h);
    body.hash_into(&mut h);
    hash_matrices(&mut h, &body.skin_matrices(&rig));
    // All three come from version 0.20.0.
    let pinned = StateHash {
        a: 797_195_317,
        b: 3_177_717_995,
    };
    assert_eq!(h.finish(), pinned);
    assert_eq!(end, Vec3Fx::new(Fx(202_041), Fx(1_428_350), Fx(-46_083)));
    assert_eq!(
        serde_json::to_string(&body.anim).unwrap(),
        r#"{"tracks":{"2":{"blend":"Replace","weight_q16":65536,"bone_mask":61680,"current":null,"prev":null,"mix_elapsed":0,"mix_ticks":0}}}"#
    );
}

#[test]
fn rows_of_65_and_300_bones_play_and_reach_the_same_way_twice() {
    for bones in [65usize, 300] {
        let run = || {
            let rig = packed_row(bones);
            assert_eq!(rig.bones().len(), bones);
            let (mut body, mut events, mut hashes) = (Skeleton3d::new(), Vec::new(), Vec::new());
            body.anim.play(0, 0, true);
            for _ in 0..12 {
                body.step(&rig, 60, &mut events);
                let mut pose = body.evaluate(&rig);
                reach(&rig, &mut pose, [2, bones as u16 / 2, bones as u16 - 1]);
                body.set_pose_override(Some(pose));
                let mut h = StateHasher::new();
                rig.hash_into(&mut h);
                body.hash_into(&mut h);
                hash_matrices(&mut h, &body.skin_matrices(&rig));
                hashes.push(h.finish());
            }
            hashes
        };
        let (first, second) = (run(), run());
        assert_eq!(first, second);
        assert!(first.windows(2).all(|w| w[0] != w[1]), "it stands still");
    }
}

#[test]
fn the_end_of_a_long_row_reaches_its_target() {
    for bones in [65u16, 300] {
        let rig = row(usize::from(bones));
        let mut pose = rig.setup_pose_eval();
        let target = reach(&rig, &mut pose, [2, bones / 2, bones - 1]);
        let off = pose.world_pos(Bone3dId(bones - 1)).sub_sat(target).length();
        assert!(off < Fx::ratio(1, 4), "{bones} bones: off by {off:?}");
    }
}

#[test]
fn a_bone_is_where_all_the_bones_above_it_put_it() {
    // Around every length at which a walk up the row changes how it goes.
    let rig = row(1100);
    let mut pose = rig.setup_pose_eval();
    reach(&rig, &mut pose, [100, 600, 1099]);
    for (i, place) in all_places(&rig, &pose).into_iter().enumerate() {
        assert_eq!(pose.world_pos(Bone3dId(i as u16)), place.translation, "{i}");
    }
}

#[test]
fn a_row_of_65536_bones_holds_together_and_one_more_is_refused() {
    assert_eq!(MAX_BONES_3D, 65_536);
    let mut bones: Vec<BoneData3d> = (0..MAX_BONES_3D).map(bone).collect();
    for b in &mut bones {
        b.rest_pos = Vec3Fx::new(Fx::ZERO, Fx(64), Fx::ZERO);
    }
    let mut more = bones.clone();
    more.push(bones[1].clone());
    let refused = Skel3dError::TooManyBones {
        count: 65_537,
        limit: 65_536,
    };
    assert_eq!(SkeletonData3d::new(more), Err(refused));

    let rig = SkeletonData3d::new(bones).unwrap();
    assert_eq!(rig.bone_id("b65535"), Some(Bone3dId(u16::MAX)));
    assert_eq!(rig.mapped_bone(u16::MAX), Some(Bone3dId(u16::MAX)));
    let pose = rig.setup_pose_eval();
    let last = all_places(&rig, &pose)[65_535].translation;
    assert_eq!(pose.world_pos(Bone3dId(u16::MAX)), last);
}

#[test]
fn a_clip_moves_the_bones_past_the_64th_unless_its_track_has_a_mask() {
    let rig = packed_row(130);
    let mut body = Skeleton3d::new();
    body.anim.play(0, 0, true);
    let mut events = Vec::new();
    (0..9).for_each(|_| body.step(&rig, 60, &mut events));
    let rest = rig.rest_local_trs();
    let moved = |body: &Skeleton3d| -> Vec<usize> {
        let pose = body.evaluate(&rig);
        (0..130).filter(|&i| pose.local[i] != rest[i]).collect()
    };
    assert_eq!(moved(&body), (0..130).collect::<Vec<_>>());
    body.anim.set_track_mask(0, 0b1010);
    assert_eq!(moved(&body), [1, 3]);
}

#[test]
fn a_saved_pose_whose_bones_go_round_in_a_ring_is_no_endless_walk() {
    let rig = row(3);
    let mut saved = serde_json::to_value(rig.setup_pose_eval()).unwrap();
    saved["parents"] = serde_json::json!([2, 0, 1]);
    let pose: Pose3dEval = serde_json::from_value(saved).unwrap();
    let _ = pose.world_pos(Bone3dId(1));
}
