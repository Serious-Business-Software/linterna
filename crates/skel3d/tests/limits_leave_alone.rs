//! A bone that is within its limit keeps its rotation bit for bit, at rest above all, whatever the axis and the range are.

use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx};
use skel3d::{Bone3dId, BoneData3d, JointLimit3d, JointLimits3d, SkeletonData3d};

const BONE: Bone3dId = Bone3dId(0);

fn turn(axis: Vec3Fx, degrees: i32) -> QuatFx {
    QuatFx::from_axis_angle(axis, Angle::from_degrees(degrees))
}

fn one_bone(rest_rot: QuatFx) -> SkeletonData3d {
    let bone = BoneData3d {
        name: "b".into(),
        parent: None,
        rest_pos: Vec3Fx::ZERO,
        rest_rot,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    };
    SkeletonData3d::new(vec![bone]).unwrap()
}

/// How far a bone that is `turned` from its rest is moved, in degrees, or nothing if it keeps its bits.
fn moved(rig: &SkeletonData3d, limit: JointLimit3d, turned: QuatFx) -> Option<Fx> {
    let limits = JointLimits3d::new(rig, [(BONE, limit)]).unwrap();
    let mut pose = rig.setup_pose_eval();
    let given = pose.local[0].rot.mul(turned);
    pose.local[0].rot = given;
    limits.clamp(rig, &mut pose);
    let now = pose.local[0].rot;
    (now != given).then(|| now.angle_between(given).to_degrees_fx().abs())
}

/// Every direction of a cube of 21 by 21 by 21 but the middle.
fn axes() -> Vec<Vec3Fx> {
    let steps = || (-10..=10).map(|v| Fx::ratio(v, 10));
    let rows = steps().flat_map(|x| steps().map(move |y| (x, y)));
    let all = rows.flat_map(|(x, y)| steps().map(move |z| Vec3Fx::new(x, y, z)));
    all.filter(|&v| v != Vec3Fx::ZERO).collect()
}

fn rests() -> [QuatFx; 3] {
    let aside = Vec3Fx::new(Fx(40_000), Fx(-30_000), Fx(50_000));
    [QuatFx::IDENTITY, turn(aside, 77), turn(Vec3Fx::X, 180)]
}

#[test]
fn a_bone_at_rest_stays_there() {
    let axes = axes();
    assert_eq!(axes.len(), 9_260);
    for rest in rests() {
        let rig = one_bone(rest);
        for (swing, twist) in [(0, 0), (1, 180), (50, 12), (90, 5), (179, 0)] {
            let bad: Vec<_> = axes
                .iter()
                .filter_map(|&axis| {
                    let cone = JointLimit3d::cone(axis, swing, twist);
                    Some((axis, moved(&rig, cone, QuatFx::IDENTITY)?))
                })
                .collect();
            let first = bad.first();
            assert!(bad.is_empty(), "{swing}: {} of 9260, {first:?}", bad.len());
        }
        for (min, max) in [(0, 0), (0, 150), (-180, 0), (-3, 180)] {
            for &axis in &axes {
                let hinge = JointLimit3d::hinge(axis, min, max);
                let by = moved(&rig, hinge, QuatFx::IDENTITY);
                assert_eq!(by, None, "{axis:?} from {min} to {max}");
            }
        }
    }
}

#[test]
fn a_bone_in_the_middle_of_a_cone_about_another_direction_stays_there() {
    let rig = one_bone(rests()[1]);
    let mut bad = 0;
    for (i, &axis) in axes().iter().enumerate().step_by(3) {
        // The middle is where the bone points once it has turned.
        let turned = turn(axes()[(i * 37 + 5) % 9_260], (i as i32 * 7) % 100 + 1);
        let cone = JointLimit3d::cone(axis, 20, 180).centered_on(turned.rotate(axis));
        bad += i32::from(moved(&rig, cone, turned).is_some());
    }
    assert_eq!(bad, 0);
}

#[test]
fn a_bone_anywhere_within_its_limit_stays_there() {
    let rigs = rests().map(one_bone);
    for (i, &axis) in axes().iter().enumerate() {
        let i = i as i32;
        let rig = &rigs[i as usize % 3];
        let across = [Vec3Fx::X, Vec3Fx::Y, Vec3Fx::Z]
            .into_iter()
            .min_by_key(|v| v.dot(axis).abs())
            .unwrap()
            .cross(axis);
        let toward = turn(axis, i * 13).rotate(across);
        let (swing, twist) = (i * 11 % 166, i * 17 % 181);
        for (lean, roll) in [
            (swing, twist),
            (swing, -twist),
            (0, twist),
            (swing / 2, -twist / 3),
        ] {
            let turned = turn(toward, lean).mul(turn(axis, roll));
            let by = moved(rig, JointLimit3d::cone(axis, swing, twist), turned);
            assert_eq!(by, None, "{axis:?} {swing} {twist}: {lean} {roll}");
        }
    }
}

#[test]
fn a_hinge_holds_from_end_to_end_and_half_a_turn_is_both_ends() {
    let rigs = rests().map(one_bone);
    for (i, &axis) in axes().iter().enumerate() {
        let rig = &rigs[i % 3];
        for (min, max) in [(-180, 30), (-30, 180), (-180, 180), (-113, 37), (170, 180)] {
            for angle in [min, min + 1, (min + max) / 2, max - 1, max] {
                let by = moved(rig, JointLimit3d::hinge(axis, min, max), turn(axis, angle));
                assert_eq!(by, None, "{axis:?} from {min} to {max}: {angle}");
            }
        }
        // Half a turn from the other side is the same place.
        for (min, max, angle) in [(-180, 30, 180), (-30, 180, -180)] {
            let by = moved(rig, JointLimit3d::hinge(axis, min, max), turn(axis, angle));
            assert_eq!(by, None, "{axis:?} from {min} to {max}: {angle}");
        }
    }
}
