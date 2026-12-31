//! A joint that was modelled bent has the range that an anatomy book gives, counted from where it is straight.

use fixed::{Affine3, Angle, Fx, QuatFx, StateHash, Vec3Fx};
use game::StateHasher;
use skel3d::{
    Bone3dId, BoneData3d, JointLimit3d, JointLimits3d, Pose3dEval, Skel3dError, SkeletonData3d,
    TwoBoneIk3d,
};

const DOWN: Vec3Fx = Vec3Fx::new(Fx::ZERO, Fx(-65_536), Fx::ZERO);
const UPPER: Bone3dId = Bone3dId(0);
const ELBOW: Bone3dId = Bone3dId(1);
const HAND: Bone3dId = Bone3dId(2);
/// How far the elbow is bent at rest.
const BENT: i32 = 113;

fn turn(axis: Vec3Fx, degrees: i32) -> QuatFx {
    QuatFx::from_axis_angle(axis, Angle::from_degrees(degrees))
}

/// An arm of two bones of 1 unit along x, and a hand. The elbow is bent and the lower bone turned about itself at rest.
fn arm(bent: i32) -> SkeletonData3d {
    let bone = |name: &str, parent: Option<u16>, rest_pos: Vec3Fx, rest_rot: QuatFx| BoneData3d {
        name: name.into(),
        parent: parent.map(Bone3dId),
        rest_pos,
        rest_rot,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    };
    let fore = turn(Vec3Fx::Z, bent).mul(turn(Vec3Fx::X, 40));
    SkeletonData3d::new(vec![
        bone("upper", None, Vec3Fx::Y, turn(Vec3Fx::Y, 25)),
        bone("fore", Some(0), Vec3Fx::X, fore),
        bone("hand", Some(1), Vec3Fx::X, QuatFx::IDENTITY),
    ])
    .unwrap()
}

/// The hinge as the lower bone has it, since that is turned about itself.
fn hinge() -> Vec3Fx {
    turn(Vec3Fx::X, -40).rotate(Vec3Fx::Z)
}

fn elbow(rig: &SkeletonData3d, min: i32, max: i32) -> JointLimits3d {
    JointLimits3d::new(rig, [(ELBOW, JointLimit3d::hinge(hinge(), min, max))]).unwrap()
}

/// The bend of the elbow away from straight, in degrees, worked out from where the bone points.
fn bend(pose: &Pose3dEval) -> Fx {
    let d = pose.local[1].rot.rotate(Vec3Fx::X);
    assert!(d.z.abs() < Fx::ratio(1, 1000), "out of its plane: {d:?}");
    Angle::atan2(d.y, d.x).to_degrees_fx()
}

fn assert_near(a: Fx, b: Fx, what: &str) {
    assert!((a - b).abs() < Fx::ratio(1, 30), "{what}: {a:?}, not {b:?}");
}

#[test]
fn an_elbow_that_was_modelled_bent_goes_from_0_to_150() {
    let rig = arm(BENT);
    let from_rest = elbow(&rig, -BENT, 150 - BENT);
    let straight = turn(Vec3Fx::X, 40);
    let by_way = elbow(&rig, 0, 150).straight_along(&rig, ELBOW, Vec3Fx::X);
    let by_parent = elbow(&rig, 0, 150).straight_along(&rig, ELBOW, Vec3Fx::ZERO);
    let by_pose = elbow(&rig, 0, 150).counted_from(ELBOW, straight);
    for limits in [by_way.unwrap(), by_parent.unwrap(), by_pose.unwrap()] {
        for degrees in (-100..240).step_by(7) {
            let mut pose = rig.setup_pose_eval();
            pose.local[1].rot = turn(Vec3Fx::Z, degrees).mul(straight);
            let (given, mut other) = (pose.clone(), pose.clone());
            limits.clamp(&rig, &mut pose);
            from_rest.clamp(&rig, &mut other);
            // The gap from 150 round to 0 is halved at 255 degrees.
            let wanted = Fx::from_int(degrees.clamp(0, 150));
            assert_near(bend(&pose), wanted, &format!("{degrees}"));
            assert_near(bend(&other), wanted, &format!("{degrees} from rest"));
            assert_eq!(pose == given, (0..=150).contains(&degrees), "{degrees}");
        }
    }
}

#[test]
fn a_range_that_from_rest_would_go_past_half_a_turn_holds() {
    let rig = arm(-100);
    let limits = elbow(&rig, 0, 150).straight_along(&rig, ELBOW, Vec3Fx::ZERO);
    let limits = limits.unwrap();
    // Even the rest pose is outside of it.
    let mut pose = rig.setup_pose_eval();
    limits.clamp(&rig, &mut pose);
    assert_near(bend(&pose), Fx::ZERO, "at rest");
    for degrees in [1, 90, 149] {
        pose.local[1].rot = turn(Vec3Fx::Z, degrees).mul(turn(Vec3Fx::X, 40));
        let given = pose.clone();
        limits.clamp(&rig, &mut pose);
        assert_eq!(pose, given, "{degrees}");
    }
}

#[test]
fn a_shoulder_counts_from_an_arm_that_hangs() {
    let rig = arm(BENT);
    let cone = JointLimit3d::cone(Vec3Fx::X, 80, 30);
    let limits = JointLimits3d::new(&rig, [(UPPER, cone)]).unwrap();
    let limits = limits.straight_along(&rig, UPPER, DOWN).unwrap();
    for away in [Vec3Fx::X, Vec3Fx::Z, Vec3Fx::Z.neg()] {
        for degrees in [10, 79, 81, 120, 175] {
            let mut pose = rig.setup_pose_eval();
            let points = turn(DOWN.cross(away), degrees).rotate(DOWN);
            let q = QuatFx::from_axis_angle(
                Vec3Fx::X.cross(points),
                Angle::atan2(Vec3Fx::X.cross(points).length(), points.x),
            );
            pose.local[0].rot = q;
            limits.clamp(&rig, &mut pose);
            let d = pose.local[0].rot.rotate(Vec3Fx::X);
            let from_down = Angle::atan2(d.cross(DOWN).length(), d.dot(DOWN)).to_degrees_fx();
            assert_near(from_down, Fx::from_int(degrees.min(80)), "from down");
            assert!(d.dot(away) > Fx::ZERO, "{away:?} {degrees}: {d:?}");
        }
    }
}

#[test]
fn an_arm_reaches_as_it_does_with_the_same_range_from_rest() {
    let rig = arm(BENT);
    let from_rest = elbow(&rig, -BENT, 150 - BENT);
    let straight = elbow(&rig, 0, 150);
    let straight = straight.straight_along(&rig, ELBOW, Vec3Fx::ZERO).unwrap();
    for i in 0..60 {
        let out = turn(Vec3Fx::Y, i * 31).mul(turn(Vec3Fx::Z, i * 17));
        let far = Vec3Fx::X.scale_sat(Fx::ratio(3 + i % 7 * 3, 10));
        let ik = TwoBoneIk3d {
            upper: UPPER,
            lower: ELBOW,
            effector: HAND,
            target_local: Vec3Fx::Y.add_sat(out.rotate(far)),
            pole_local: out.rotate(Vec3Fx::Z.scale_sat(Fx::from_int(3))),
            weight: Fx::ONE,
        };
        let hand = |limits: &JointLimits3d| {
            let mut pose = rig.setup_pose_eval();
            pose.apply_two_bone_ik_within(&rig, &ik, limits);
            bend(&pose);
            pose.world_pos(HAND)
        };
        let (a, b) = (hand(&from_rest), hand(&straight));
        assert!(
            a.sub_sat(b).length() < Fx::ratio(1, 500),
            "{i}: {a:?} {b:?}"
        );
        if far.x > Fx::ratio(6, 10) && far.x < Fx::from_int(2) {
            let off = b.sub_sat(ik.target_local).length();
            assert!(off < Fx::ratio(1, 200), "{i}: misses by {off:?}");
        }
    }
}

#[test]
fn what_has_no_straight_is_refused_by_name() {
    let rig = arm(BENT);
    let problem = |made: Result<JointLimits3d, Skel3dError>| match made.unwrap_err() {
        Skel3dError::BadJoint { bone, problem } => (bone, problem),
        other => panic!("{other:?}"),
    };
    let limits = elbow(&rig, 0, 150);
    let free = "has no limit that could count from there";
    assert_eq!(
        problem(limits.clone().counted_from(HAND, QuatFx::IDENTITY)),
        (HAND, free)
    );
    assert_eq!(
        problem(limits.clone().straight_along(&rig, HAND, Vec3Fx::X)),
        (HAND, free)
    );
    let along = "runs along its hinge, or is to be straight along it";
    assert_eq!(
        problem(limits.straight_along(&rig, ELBOW, Vec3Fx::Z)),
        (ELBOW, along)
    );
    let roll = JointLimits3d::new(&rig, [(ELBOW, JointLimit3d::hinge(Vec3Fx::X, 0, 9))]);
    assert_eq!(
        problem(roll.unwrap().straight_along(&rig, ELBOW, Vec3Fx::X)),
        (ELBOW, along)
    );
}

#[test]
fn where_a_limit_counts_from_is_saved_and_hashed() {
    let rig = arm(BENT);
    let hash = |limits: &JointLimits3d| {
        let mut h = StateHasher::new();
        limits.hash_into(&mut h);
        h.finish()
    };
    let plain = elbow(&rig, 0, 150);
    // As it was before a limit could count from anywhere else.
    assert_eq!(
        hash(&plain),
        StateHash {
            a: 1814911880,
            b: 1707257611
        }
    );
    let from = |degrees| plain.clone().counted_from(ELBOW, turn(Vec3Fx::Z, degrees));
    let (one, other) = (from(10).unwrap(), from(11).unwrap());
    assert_ne!(hash(&one), hash(&plain));
    assert_ne!(hash(&one), hash(&other));
    assert_eq!(
        one.clone().counted_from(ELBOW, turn(Vec3Fx::Z, 11)),
        Ok(other)
    );
    let text = serde_json::to_string(&one).unwrap();
    assert_eq!(serde_json::from_str::<JointLimits3d>(&text).unwrap(), one);
}
