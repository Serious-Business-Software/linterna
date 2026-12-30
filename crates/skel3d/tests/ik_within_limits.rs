//! An arm that reaches keeps its limits, gets as near as they let it, and reaches as before when they allow it.

use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx};
use skel3d::{
    Bone3dId, BoneData3d, JointLimit3d, JointLimits3d, Pose3dEval, SkeletonData3d, TwoBoneIk3d,
};

const DOWN: Vec3Fx = Vec3Fx::new(Fx::ZERO, Fx(-65_536), Fx::ZERO);
const UPPER: Bone3dId = Bone3dId(1);
const LOWER: Bone3dId = Bone3dId(2);
const HAND: Bone3dId = Bone3dId(3);

fn turn(axis: Vec3Fx, degrees: i32) -> QuatFx {
    QuatFx::from_axis_angle(axis, Angle::from_degrees(degrees))
}

fn tenths(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::ratio(x, 10), Fx::ratio(y, 10), Fx::ratio(z, 10))
}

/// A chest that is turned and an arm of 1.0 and 0.9 whose bones run along x and lean a little at rest.
fn arm() -> SkeletonData3d {
    let bones = [
        (tenths(3, 12, -2), turn(Vec3Fx::Y, 30)),
        (tenths(2, 0, 0), turn(Vec3Fx::Z, -15)),
        (tenths(10, 0, 0), turn(Vec3Fx::Y, 10)),
        (tenths(9, 0, 0), QuatFx::IDENTITY),
    ];
    let bone = |(i, (rest_pos, rest_rot)): (usize, (Vec3Fx, QuatFx))| BoneData3d {
        name: format!("b{i}"),
        parent: i.checked_sub(1).map(|p| Bone3dId(p as u16)),
        rest_pos,
        rest_rot,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    };
    SkeletonData3d::new(bones.into_iter().enumerate().map(bone).collect()).unwrap()
}

fn hinge() -> JointLimit3d {
    // Folds the forearm forward, toward -z.
    JointLimit3d::hinge(Vec3Fx::Y, 0, 150)
}

fn reach(target_local: Vec3Fx, pole_local: Vec3Fx) -> TwoBoneIk3d {
    TwoBoneIk3d {
        upper: UPPER,
        lower: LOWER,
        effector: HAND,
        target_local,
        pole_local,
        weight: Fx::ONE,
    }
}

fn miss(pose: &Pose3dEval, target: Vec3Fx) -> Fx {
    pose.world_pos(HAND).sub_sat(target).length()
}

fn apart(a: Vec3Fx, b: Vec3Fx) -> Fx {
    Angle::atan2(a.cross(b).length(), a.dot(b)).to_degrees_fx()
}

/// Degrees of bend at the elbow, which must have no other turn.
fn bend(rig: &SkeletonData3d, pose: &Pose3dEval) -> Fx {
    let q = rig.bones()[2].rest_rot.conjugate().mul(pose.local[2].rot);
    assert!(apart(q.rotate(Vec3Fx::Y), Vec3Fx::Y) < Fx::ratio(1, 20));
    let x = q.rotate(Vec3Fx::X);
    Angle::atan2(x.z.neg(), x.x).to_degrees_fx()
}

/// Places all round the shoulder, `far` tenths away.
fn all_round(far: i32) -> Vec<Vec3Fx> {
    let mut all = Vec::new();
    for yaw in (0..360).step_by(30) {
        for pitch in (-75..=75).step_by(25) {
            let q = turn(Vec3Fx::Y, yaw).mul(turn(Vec3Fx::Z, pitch));
            all.push(q.rotate(tenths(far, 0, 0)));
        }
    }
    all
}

#[test]
fn an_elbow_with_one_hinge_reaches_what_a_free_one_reaches() {
    let rig = arm();
    let limits = JointLimits3d::new(&rig, [(LOWER, hinge())]).unwrap();
    let shoulder = rig.setup_pose_eval().world_pos(UPPER);
    for far in [6, 10, 15, 18] {
        for (i, away) in all_round(far).into_iter().enumerate() {
            let target = shoulder.add_sat(away);
            let pole = shoulder.add_sat(tenths(1, -20, 3));
            let mut pose = rig.setup_pose_eval();
            pose.apply_two_bone_ik_within(&rig, &reach(target, pole), &limits);
            let off = miss(&pose, target);
            assert!(off < Fx::ratio(1, 200), "{far} {i}: misses by {off:?}");
            let bend = bend(&rig, &pose);
            assert!(bend > Fx::ZERO && bend < Fx::from_int(150));

            // The elbow is on the side of the pole, where the free one is.
            let mut free = rig.setup_pose_eval();
            free.apply_two_bone_ik(&rig, &reach(target, pole));
            let off = pose.world_pos(LOWER).sub_sat(free.world_pos(LOWER));
            assert!(off.length() < Fx::ratio(1, 50), "{far} {i}: {off:?}");
        }
    }
}

#[test]
fn a_target_too_near_or_too_far_stops_the_elbow_at_its_ends() {
    let rig = arm();
    let limits = JointLimits3d::new(&rig, [(LOWER, JointLimit3d::hinge(Vec3Fx::Y, 20, 90))]);
    let limits = limits.unwrap();
    let shoulder = rig.setup_pose_eval().world_pos(UPPER);
    for (far, end) in [(1, 90), (5, 90), (19, 20), (40, 20)] {
        for away in all_round(far) {
            let target = shoulder.add_sat(away);
            let mut pose = rig.setup_pose_eval();
            pose.apply_two_bone_ik_within(&rig, &reach(target, tenths(0, -40, 0)), &limits);
            let bend = bend(&rig, &pose);
            let off = (bend - Fx::from_int(end)).abs();
            assert!(off < Fx::ratio(1, 20), "{far}: {bend:?}");
            // It still points at the target.
            let aim = pose.world_pos(HAND).sub_sat(shoulder);
            assert!(apart(aim, away) < Fx::ratio(1, 5), "{far}: {aim:?}");
        }
    }
}

#[test]
fn a_shoulder_stays_within_its_cone_and_the_forearm_makes_up_for_it() {
    let rig = arm();
    let below = rig.bones()[1].rest_rot.conjugate().rotate(DOWN);
    let cone = JointLimit3d::cone(Vec3Fx::X, 85, 90).centered_on(below);
    let shoulder = rig.setup_pose_eval().world_pos(UPPER);
    for with_hinge in [false, true] {
        let elbow = if with_hinge {
            hinge()
        } else {
            JointLimit3d::cone(Vec3Fx::X, 140, 180)
        };
        let limits = JointLimits3d::new(&rig, [(UPPER, cone), (LOWER, elbow)]).unwrap();
        let (mut stopped, mut farther, mut misses) = (0, 0, [0i64; 2]);
        for away in all_round(14) {
            let target = shoulder.add_sat(away);
            let ik = reach(target, shoulder.add_sat(tenths(0, 20, 5)));
            let mut pose = rig.setup_pose_eval();
            pose.apply_two_bone_ik_within(&rig, &ik, &limits);
            let mut clamped = pose.clone();
            limits.clamp(&rig, &mut clamped);
            assert_eq!(pose, clamped, "the clamp still had something to do");
            // The chest only turns about y, so up is up.
            let rise = pose.world_pos(LOWER).y - shoulder.y;
            assert!(rise < Fx::ZERO, "the elbow rose by {rise:?}");

            // Held to the limits only afterwards, the arm that wanted to rise misses by more.
            let mut late = rig.setup_pose_eval();
            late.apply_two_bone_ik(&rig, &ik);
            let wanted = late.local[1].rot;
            limits.clamp(&rig, &mut late);
            if late.local[1].rot != wanted {
                stopped += 1;
                let off = [miss(&pose, target), miss(&late, target)];
                farther += i32::from(off[0] > off[1] + Fx(64));
                (0..2).for_each(|i| misses[i] += i64::from(off[i].0));
            }
        }
        assert!(stopped > 40, "{with_hinge}: {stopped}");
        // With one hinge the forearm can go only where the shoulder's twist lets it, so not every try is better.
        assert!(with_hinge || farther == 0, "{farther} of {stopped}");
        assert!(misses[0] * 4 < misses[1] * 3, "{with_hinge}: {misses:?}");
    }
}

#[test]
fn a_part_of_the_way_is_within_the_limits_too() {
    let rig = arm();
    let limits = JointLimits3d::new(&rig, [(LOWER, hinge())]).unwrap();
    let mut start = rig.setup_pose_eval();
    // A clip has bent it the wrong way.
    start.local[2].rot = rig.bones()[2].rest_rot.mul(turn(Vec3Fx::Y, -80));
    let target = tenths(5, 5, -8);
    let mut last = Fx(i32::MAX);
    for quarter in 1..=4 {
        let mut pose = start.clone();
        let ik = TwoBoneIk3d {
            weight: Fx::ratio(quarter, 4),
            ..reach(target, tenths(0, -40, 0))
        };
        pose.apply_two_bone_ik_within(&rig, &ik, &limits);
        let bend = bend(&rig, &pose);
        assert!(bend > -Fx::ratio(1, 20), "{quarter}: {bend:?}");
        let off = miss(&pose, target);
        assert!(off < last, "{quarter}: {off:?}");
        last = off;
    }
    assert!(last < Fx::ratio(1, 200), "{last:?}");
}

#[test]
fn without_a_limit_on_either_bone_nothing_is_different() {
    let rig = arm();
    let none = JointLimits3d::default();
    let elsewhere = JointLimits3d::new(&rig, [(HAND, hinge())]).unwrap();
    let mut start = rig.setup_pose_eval();
    start.local[3].rot = turn(Vec3Fx::Z, 77);
    for away in all_round(12) {
        for weight in [Fx::ZERO, Fx::ratio(1, 3), Fx::ONE] {
            let ik = TwoBoneIk3d {
                weight,
                ..reach(away, DOWN)
            };
            let mut free = start.clone();
            free.apply_two_bone_ik(&rig, &ik);
            for limits in [&none, &elsewhere] {
                let mut pose = start.clone();
                pose.apply_two_bone_ik_within(&rig, &ik, limits);
                assert_eq!(pose, free);
            }
        }
    }
}

#[test]
fn odd_requests_are_no_trouble() {
    let rig = arm();
    let limits = JointLimits3d::new(&rig, [(UPPER, hinge()), (LOWER, hinge())]).unwrap();
    let shoulder = rig.setup_pose_eval().world_pos(UPPER);
    let far = Vec3Fx::splat(Fx(i32::MAX));
    for target in [shoulder, far, far.neg(), Vec3Fx::ZERO] {
        for pole in [shoulder, target, far] {
            for [upper, lower, effector] in [[1, 2, 3], [1, 1, 3], [2, 1, 3], [1, 2, 2], [1, 2, 9]]
            {
                let ik = TwoBoneIk3d {
                    upper: Bone3dId(upper),
                    lower: Bone3dId(lower),
                    effector: Bone3dId(effector),
                    ..reach(target, pole)
                };
                let mut pose = rig.setup_pose_eval();
                pose.apply_two_bone_ik_within(&rig, &ik, &limits);
                let mut clamped = pose.clone();
                limits.clamp(&rig, &mut clamped);
                assert_eq!(pose, clamped);
            }
        }
    }
}
