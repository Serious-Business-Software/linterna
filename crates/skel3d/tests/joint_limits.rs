//! No clip gets an elbow past its ends, and one between them is left exactly as it was.

use assets3d::{RawClipAsset3d, RawInterp3d, RawTrack3d, RawTrackKind3d};
use fixed::{Affine3, Angle, Fx, QuatFx, StateHash, Vec3Fx};
use game::StateHasher;
use skel3d::{
    Bone3dId, BoneData3d, JointLimit3d, JointLimits3d, Pose3dEval, Skel3dError, Skeleton3d,
    SkeletonData3d, TwoBoneIk3d,
};

const ELBOW: Bone3dId = Bone3dId(2);

fn turn(axis: Vec3Fx, degrees: i32) -> QuatFx {
    QuatFx::from_axis_angle(axis, Angle::from_degrees(degrees))
}

fn units(v: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::from_int(v), Fx::ZERO, Fx::ZERO)
}

/// A chest with an arm along x whose bones are already turned a little at rest.
fn arm() -> SkeletonData3d {
    let rests = [
        QuatFx::IDENTITY,
        turn(Vec3Fx::Z, 20),
        turn(Vec3Fx::Y, -35),
        turn(Vec3Fx::X, 50),
    ];
    let bone = |(i, rest_rot): (usize, QuatFx)| BoneData3d {
        name: format!("b{i}"),
        parent: i.checked_sub(1).map(|p| Bone3dId(p as u16)),
        rest_pos: units(i.min(1) as i32),
        rest_rot,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    };
    SkeletonData3d::new(rests.into_iter().enumerate().map(bone).collect()).unwrap()
}

fn limits(rig: &SkeletonData3d) -> JointLimits3d {
    JointLimits3d::new(rig, [(ELBOW, JointLimit3d::hinge(Vec3Fx::Z, 0, 150))]).unwrap()
}

/// Degrees of bend at the elbow, worked out without quaternions, and how far its hinge leans, which must be nothing.
fn bend(rig: &SkeletonData3d, pose: &Pose3dEval) -> [Fx; 2] {
    let q = rig.bones()[2].rest_rot.conjugate().mul(pose.local[2].rot);
    let (x, z) = (q.rotate(Vec3Fx::X), q.rotate(Vec3Fx::Z));
    let lean = Angle::atan2(z.cross(Vec3Fx::Z).length(), z.z);
    [Angle::atan2(x.y, x.x), lean].map(Angle::to_degrees_fx)
}

/// Turns every joint every way, one key each tenth of a second.
fn wild_clip() -> RawClipAsset3d {
    let axes = [
        Vec3Fx::X,
        Vec3Fx::Y,
        Vec3Fx::Z,
        Vec3Fx::new(Fx(40_000), Fx(-30_000), Fx(50_000)),
        Vec3Fx::new(Fx(-9_000), Fx(60_000), Fx(20_000)),
    ];
    let key = |joint: usize, k: usize| {
        turn(
            axes[(joint + k) % 5],
            (k * 67 + joint * 131) as i32 % 360 - 180,
        )
    };
    let track = |joint: usize| RawTrack3d {
        joint: joint as u16,
        interp: RawInterp3d::Linear,
        times_us: (0..40).map(|k| k * 100_000).collect(),
        values: RawTrackKind3d::Rotation((0..40).map(|k| key(joint, k)).collect()),
        tangents: None,
    };
    RawClipAsset3d {
        name: "wild".into(),
        duration_us: 4_000_000,
        tracks: (1..4).map(track).collect(),
        events: Vec::new(),
    }
}

#[test]
fn no_clip_gets_an_elbow_past_its_ends() {
    let rig = arm().with_clips(vec![wild_clip()]).unwrap();
    let limits = limits(&rig);
    let (mut body, mut events, mut held) = (Skeleton3d::new(), Vec::new(), 0);
    body.anim.play(0, 0, true);
    for tick in 0..480 {
        body.step(&rig, 60, &mut events);
        let clip = body.evaluate(&rig);
        let mut pose = clip.clone();
        limits.clamp(&rig, &mut pose);
        let [bend, lean] = bend(&rig, &pose);
        let slack = Fx::ratio(1, 20);
        assert!(bend >= -slack && bend <= Fx::from_int(150) + slack);
        assert!(lean < slack, "tick {tick}: {lean:?}");
        held += i32::from(pose.local[2].rot != clip.local[2].rot);
        assert_eq!(pose.local[2].pos, clip.local[2].pos);
        assert!([0, 1, 3].iter().all(|&i| pose.local[i] == clip.local[i]));
        let once = pose.clone();
        limits.clamp(&rig, &mut pose);
        assert_eq!(pose, once, "tick {tick}: twice is not once");
    }
    assert!(held > 240, "the clip hardly broke a limit: {held}");
}

#[test]
fn a_joint_goes_to_the_nearer_end_and_one_inside_is_left_alone() {
    let rig = arm();
    let limits = limits(&rig);
    let elbow_at = |given: QuatFx| {
        let mut pose = rig.setup_pose_eval();
        pose.local[2].rot = rig.bones()[2].rest_rot.mul(given);
        let before = pose.local[2].rot;
        limits.clamp(&rig, &mut pose);
        let bend = bend(&rig, &pose)[0];
        (bend, pose.local[2].rot == before)
    };
    for inside in [0, 1, 40, 90, 149, 150] {
        assert!(elbow_at(turn(Vec3Fx::Z, inside)).1, "{inside} was changed");
    }
    // 250 degrees is 100 past one end and 110 before the other.
    for (given, end) in [(-20, 0), (-100, 0), (170, 150), (180, 150), (250, 150)] {
        let bend = elbow_at(turn(Vec3Fx::Z, given)).0;
        let off = (bend - Fx::from_int(end)).abs();
        assert!(off < Fx::ratio(1, 20), "{given} became {bend:?}");
    }
    // What turns about another axis is dropped, and the bend stays.
    let (bend, _) = elbow_at(turn(Vec3Fx::Z, 60).mul(turn(Vec3Fx::X, 40)));
    assert!((bend - Fx::from_int(60)).abs() < Fx::from_int(12));
}

#[test]
fn a_limit_that_cannot_hold_is_refused_and_names_its_bone() {
    let rig = arm();
    let refused = |bone: u16, limit: JointLimit3d| {
        let two = [(Bone3dId(1), JointLimit3d::hinge(Vec3Fx::X, 0, 9))];
        match JointLimits3d::new(&rig, two.into_iter().chain([(Bone3dId(bone), limit)])) {
            Err(Skel3dError::BadJoint { bone, problem }) => (bone.0, problem),
            other => panic!("{other:?}"),
        }
    };
    let good = JointLimit3d::hinge(Vec3Fx::X, 0, 90);
    assert_eq!(refused(4, good), (4, "is not in the skeleton"));
    assert_eq!(refused(1, good), (1, "is listed twice"));
    let nowhere = "has a limit about a direction of length 0";
    assert_eq!(
        refused(2, JointLimit3d::hinge(Vec3Fx::ZERO, 0, 9)),
        (2, nowhere)
    );
    let crossed = "has a limit whose lower end is above the upper one";
    assert_eq!(
        refused(3, JointLimit3d::hinge(Vec3Fx::X, 5, -5)),
        (3, crossed)
    );
}

#[test]
fn a_pose_with_fewer_bones_is_no_trouble() {
    let rig = arm();
    let mut pose = rig.setup_pose_eval();
    pose.local.truncate(3);
    pose.local[2].rot = turn(Vec3Fx::Z, 170);
    let limits = limits(&rig);
    limits.clamp(&rig, &mut pose);
    assert!(bend(&rig, &pose)[0] <= Fx::from_int(151));
    pose.local.truncate(1);
    let given = pose.clone();
    limits.clamp(&rig, &mut pose);
    assert_eq!(pose, given);
}

#[test]
fn limits_are_saved_and_hashed() {
    let rig = arm();
    let hash = |l: &JointLimits3d| {
        let mut h = StateHasher::new();
        l.hash_into(&mut h);
        h.finish()
    };
    let limits = limits(&rig);
    let saved = serde_json::to_string(&limits).unwrap();
    let back: JointLimits3d = serde_json::from_str(&saved).unwrap();
    assert_eq!(back, limits);
    assert_eq!(hash(&back), hash(&limits));
    let other = JointLimits3d::new(&rig, [(ELBOW, JointLimit3d::hinge(Vec3Fx::Z, 0, 149))]);
    let same = JointLimits3d::new(&rig, [(ELBOW, JointLimit3d::hinge(Vec3Fx::Z, 0, 150))]);
    assert_ne!(hash(&other.unwrap()), hash(&same.unwrap()));
}

#[test]
fn without_limits_everything_hashes_as_in_0_20_0() {
    // The row of 64 bones that `large_skeletons.rs` pins, with a clamp that has nothing to hold.
    let bone = |i: usize| BoneData3d {
        name: format!("b{i}"),
        parent: i.checked_sub(1).map(|p| Bone3dId(p as u16)),
        rest_pos: Vec3Fx::new(
            Fx(1000 + i as i32 * 37),
            Fx(30_000),
            Fx(-500 * (i as i32 % 5)),
        ),
        rest_rot: turn(Vec3Fx::Z, i as i32 % 7 - 3),
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    };
    let rig = SkeletonData3d::new((0..64).map(bone).collect()).unwrap();
    let mut pose = rig.setup_pose_eval();
    let ik = TwoBoneIk3d {
        upper: Bone3dId(20),
        lower: Bone3dId(40),
        effector: Bone3dId(63),
        target_local: pose.world_pos(Bone3dId(63)).scale_sat(Fx::ratio(3, 4)),
        pole_local: Vec3Fx::X,
        weight: Fx::ONE,
    };
    pose.apply_two_bone_ik(&rig, &ik);
    let look = skel3d::LookAtIk3d {
        bone: Bone3dId(63),
        target_local: Vec3Fx::X,
        max_angle: Angle::from_degrees(60),
        weight: Fx::ONE,
    };
    pose.apply_look_at_ik(&rig, &look);
    JointLimits3d::default().clamp(&rig, &mut pose);
    let mut body = Skeleton3d::new();
    body.set_pose_override(Some(pose));
    body.anim.set_track_mask(2, 0xF0F0);
    let mut h = StateHasher::new();
    rig.hash_into(&mut h);
    body.hash_into(&mut h);
    for m in body.skin_matrices(&rig) {
        for v in [m.cols[0], m.cols[1], m.cols[2], m.translation] {
            [v.x, v.y, v.z].into_iter().for_each(|v| h.write_fx(v));
        }
    }
    let of_0_20_0 = StateHash {
        a: 797_195_317,
        b: 3_177_717_995,
    };
    assert_eq!(h.finish(), of_0_20_0);
}
