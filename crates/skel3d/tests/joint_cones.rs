//! A shoulder and a wrist lean and turn only as far as they may, whatever a clip does.

use assets3d::{RawClipAsset3d, RawInterp3d, RawTrack3d, RawTrackKind3d};
use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx};
use game::StateHasher;
use skel3d::{
    Bone3dId, BoneData3d, JointLimit3d, JointLimits3d, Pose3dEval, Skel3dError, Skeleton3d,
    SkeletonData3d,
};

const DOWN: Vec3Fx = Vec3Fx::new(Fx::ZERO, Fx(-65_536), Fx::ZERO);
const SHOULDER: Bone3dId = Bone3dId(1);
const ELBOW: Bone3dId = Bone3dId(2);
const WRIST: Bone3dId = Bone3dId(3);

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
    let below = rig.bones()[1].rest_rot.conjugate().rotate(DOWN);
    let all = [
        (ELBOW, JointLimit3d::hinge(Vec3Fx::Z, 0, 150)),
        (WRIST, JointLimit3d::cone(Vec3Fx::X, 70, 10)),
        (
            SHOULDER,
            JointLimit3d::cone(Vec3Fx::X, 88, 90).centered_on(below),
        ),
    ];
    JointLimits3d::new(rig, all).unwrap()
}

/// Signed degrees from `a` to `b` round `axis`, worked out without quaternions.
fn degrees(axis: Vec3Fx, a: Vec3Fx, b: Vec3Fx) -> Fx {
    let flat = |v: Vec3Fx| v.sub_sat(axis.scale_sat(v.dot(axis)));
    let (a, b) = (flat(a), flat(b));
    Angle::atan2(axis.dot(a.cross(b)), a.dot(b)).to_degrees_fx()
}

fn apart(a: Vec3Fx, b: Vec3Fx) -> Fx {
    Angle::atan2(a.cross(b).length(), a.dot(b)).to_degrees_fx()
}

fn from_rest(rig: &SkeletonData3d, pose: &Pose3dEval, bone: Bone3dId) -> QuatFx {
    let i = usize::from(bone.0);
    rig.bones()[i].rest_rot.conjugate().mul(pose.local[i].rot)
}

fn twist(q: QuatFx, axis: Vec3Fx) -> Fx {
    let points = q.rotate(axis);
    let back = QuatFx::from_axis_angle(
        points.cross(axis),
        Angle::from_degrees_fx(apart(points, axis)),
    );
    degrees(axis, Vec3Fx::Y, back.rotate(q.rotate(Vec3Fx::Y)))
}

fn assert_within(rig: &SkeletonData3d, pose: &Pose3dEval, at: &str) {
    let slack = Fx::ratio(1, 20);
    let elbow = from_rest(rig, pose, ELBOW);
    let bend = degrees(Vec3Fx::Z, Vec3Fx::X, elbow.rotate(Vec3Fx::X));
    assert!(apart(elbow.rotate(Vec3Fx::Z), Vec3Fx::Z) < slack, "{at}");
    let far = Fx::from_int(150) + slack;
    assert!(bend >= -slack && bend <= far, "{at}: elbow {bend:?}");

    let wrist = from_rest(rig, pose, WRIST);
    let lean = apart(wrist.rotate(Vec3Fx::X), Vec3Fx::X);
    assert!(lean <= Fx::from_int(70) + slack, "{at}: wrist {lean:?}");
    let roll = twist(wrist, Vec3Fx::X).abs();
    assert!(roll <= Fx::from_int(10) + slack, "{at}: wrist {roll:?}");

    // The upper arm never rises above the shoulder.
    let upper = pose.local[1].rot.rotate(Vec3Fx::X);
    assert!(upper.y < Fx::ZERO, "{at}: shoulder {upper:?}");
    let roll = twist(from_rest(rig, pose, SHOULDER), Vec3Fx::X).abs();
    assert!(roll <= Fx::from_int(90) + slack, "{at}: shoulder {roll:?}");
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
fn no_clip_gets_a_joint_past_its_limit() {
    let rig = arm().with_clips(vec![wild_clip()]).unwrap();
    let limits = limits(&rig);
    let (mut body, mut events, mut held) = (Skeleton3d::new(), Vec::new(), 0);
    body.anim.play(0, 0, true);
    for tick in 0..480 {
        body.step(&rig, 60, &mut events);
        let clip = body.evaluate(&rig);
        let mut pose = clip.clone();
        limits.clamp(&rig, &mut pose);
        assert_within(&rig, &pose, &format!("tick {tick}"));
        held += (1..4)
            .filter(|&i| pose.local[i].rot != clip.local[i].rot)
            .count();
        assert!((0..4).all(|i| pose.local[i].pos == clip.local[i].pos));
        assert_eq!(pose.local[0], clip.local[0]);
        let once = pose.clone();
        limits.clamp(&rig, &mut pose);
        assert_eq!(pose, once, "tick {tick}: twice is not once");
    }
    assert!(held > 480, "the clip hardly broke a limit: {held}");
}

#[test]
fn a_cone_is_left_at_its_edge_on_the_side_that_was_wanted() {
    let rig = arm();
    let limits = limits(&rig);
    for toward in [
        Vec3Fx::Y,
        Vec3Fx::Z,
        Vec3Fx::new(Fx::ZERO, Fx(-30_000), Fx(50_000)),
    ] {
        let lean = |degrees: i32| turn(Vec3Fx::X.cross(toward), degrees);
        let clamped = |given: QuatFx| {
            let mut pose = rig.setup_pose_eval();
            pose.local[3].rot = rig.bones()[3].rest_rot.mul(given);
            let before = pose.local[3].rot;
            limits.clamp(&rig, &mut pose);
            let points = from_rest(&rig, &pose, WRIST).rotate(Vec3Fx::X);
            (points, pose.local[3].rot == before)
        };
        assert!(clamped(lean(69).mul(turn(Vec3Fx::X, 9))).1);
        for degrees in [75, 120, 175] {
            let (points, kept) = clamped(lean(degrees).mul(turn(Vec3Fx::X, 40)));
            let off = apart(points, lean(70).rotate(Vec3Fx::X));
            assert!(!kept && off < Fx::ratio(1, 20), "{degrees}: {off:?}");
        }
    }
}

#[test]
fn half_a_turn_leaves_a_cone_free() {
    let rig = arm();
    let free = JointLimits3d::new(&rig, [(WRIST, JointLimit3d::cone(Vec3Fx::X, 180, 180))]);
    let roll_only = JointLimits3d::new(&rig, [(WRIST, JointLimit3d::cone(Vec3Fx::X, 180, 5))]);
    let (free, roll_only) = (free.unwrap(), roll_only.unwrap());
    for degrees in [30, 120, 179, 180, 250] {
        let mut pose = rig.setup_pose_eval();
        pose.local[3].rot = turn(Vec3Fx::Y, degrees).mul(turn(Vec3Fx::X, degrees));
        let given = pose.clone();
        free.clamp(&rig, &mut pose);
        assert_eq!(pose, given, "{degrees}");
        let points = pose.local[3].rot.rotate(Vec3Fx::X);
        roll_only.clamp(&rig, &mut pose);
        let off = pose.local[3].rot.rotate(Vec3Fx::X).sub_sat(points).length();
        assert!(off < Fx::ratio(1, 1000), "{degrees} moved by {off:?}");
    }
}

#[test]
fn a_cone_about_nothing_is_refused_and_its_center_counts_in_the_hash() {
    let rig = arm();
    let cone = JointLimit3d::cone(Vec3Fx::X, 9, 9);
    let aside = JointLimits3d::new(&rig, [(WRIST, cone.centered_on(Vec3Fx::ZERO))]);
    let nowhere = Skel3dError::BadJoint {
        bone: WRIST,
        problem: "has a limit about a direction of length 0",
    };
    assert_eq!(aside, Err(nowhere));
    let hash = |limit: JointLimit3d| {
        let limits = JointLimits3d::new(&rig, [(WRIST, limit)]).unwrap();
        let saved = serde_json::to_string(&limits).unwrap();
        assert_eq!(
            serde_json::from_str::<JointLimits3d>(&saved).unwrap(),
            limits
        );
        let mut h = StateHasher::new();
        limits.hash_into(&mut h);
        h.finish()
    };
    assert_ne!(hash(cone), hash(cone.centered_on(DOWN)));
    assert_ne!(hash(cone), hash(JointLimit3d::cone(Vec3Fx::X, 8, 9)));
}
