//! A wrist leans far up and down but not far to the sides.

use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx};
use game::StateHasher;
use skel3d::{Bone3dId, BoneData3d, JointLimit3d, JointLimits3d, Skel3dError, SkeletonData3d};

const WRIST: Bone3dId = Bone3dId(0);
/// A twentieth of a degree.
const SLACK: Fx = Fx(65_536 / 20);

fn turn(axis: Vec3Fx, degrees: i32) -> QuatFx {
    QuatFx::from_axis_angle(axis, Angle::from_degrees(degrees))
}

fn rig() -> SkeletonData3d {
    let bone = BoneData3d {
        name: "wrist".into(),
        parent: None,
        rest_pos: Vec3Fx::ZERO,
        rest_rot: turn(Vec3Fx::new(Fx(40_000), Fx(-30_000), Fx(50_000)), 77),
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    };
    SkeletonData3d::new(vec![bone]).unwrap()
}

/// The hand runs along x. It leans `up` degrees along y and `side` degrees along z, and turns `twist` about itself.
fn oval(up: i32, side: i32, twist: i32) -> JointLimits3d {
    let limit = JointLimit3d::oval(Vec3Fx::X, up, Vec3Fx::Z, side, twist);
    JointLimits3d::new(&rig(), [(WRIST, limit)]).unwrap()
}

/// A hand that leans `lean` degrees, `around` degrees from up toward the side, and turns by `roll`.
fn leaning(lean: Angle, around: Angle, roll: i32) -> QuatFx {
    let across = QuatFx::from_axis_angle(Vec3Fx::X, around).rotate(Vec3Fx::Z);
    QuatFx::from_axis_angle(across, lean).mul(turn(Vec3Fx::X, roll))
}

/// Degrees up and to the side.
fn flat(up: Fx, side: Fx) -> Vec3Fx {
    Vec3Fx::new(up, side, Fx::ZERO)
}

fn whole(up: i32, side: i32) -> Vec3Fx {
    flat(Fx::from_int(up), Fx::from_int(side))
}

fn between(a: Vec3Fx, b: Vec3Fx) -> Fx {
    a.sub_sat(b).length()
}

/// How far the hand leans up and to the side: the angle, shared out as the direction is.
fn leans(q: QuatFx) -> Vec3Fx {
    let d = q.rotate(Vec3Fx::X);
    let off = flat(d.y, d.z);
    let lean = Angle::atan2(off.length(), d.x).to_degrees_fx().abs();
    off.normalize_or_zero().scale_sat(lean)
}

/// The turn from rest after the clamp, and whether the bone kept its bits.
fn clamped(limits: &JointLimits3d, turned: QuatFx) -> (QuatFx, bool) {
    let rig = rig();
    let rest = rig.bones()[0].rest_rot;
    let mut pose = rig.setup_pose_eval();
    let given = rest.mul(turned);
    pose.local[0].rot = given;
    limits.clamp(&rig, &mut pose);
    let once = pose.clone();
    limits.clamp(&rig, &mut pose);
    assert_eq!(pose, once, "twice is not once");
    (
        rest.conjugate().mul(pose.local[0].rot),
        pose.local[0].rot == given,
    )
}

/// How far a point is from the edge of an oval, by trying all of the quarter that it is in.
fn to_edge(at: Vec3Fx, up: i32, side: i32) -> Fx {
    let edge = |i: u32| {
        let (sin, cos) = Angle(i << 17).sin_cos();
        flat(
            Fx::from_int(up).mul_sat(cos),
            Fx::from_int(side).mul_sat(sin),
        )
    };
    let at = flat(at.x.abs(), at.y.abs());
    (0..=1 << 13).map(|i| between(at, edge(i))).min().unwrap()
}

/// Thousandths of the way from the middle to the edge of an oval, squared.
fn size(at: Vec3Fx, up: i32, side: i32) -> i64 {
    let share = |v: Fx, most: i32| i64::from(v.0) * 1000 / i64::from(Fx::from_int(most).0);
    (share(at.x, up).pow(2) + share(at.y, side).pow(2)) / 1000
}

#[test]
fn a_hand_goes_to_the_nearest_place_that_its_wrist_allows() {
    for (up, side) in [(66, 30), (30, 66), (90, 5), (170, 40), (45, 45)] {
        let limits = oval(up, side, 20);
        let (mut kept, mut held) = (0, 0);
        for lean in (0..175).step_by(12) {
            for around in (0..360).step_by(15) {
                let q = leaning(Angle::from_degrees(lean), Angle::from_degrees(around), 9);
                let was = leans(q);
                let (now, same) = clamped(&limits, q);
                let at = leans(now);
                let what = format!("{up} by {side}: {was:?} to {at:?}");
                let size = size(was, up, side);
                if size < 990 {
                    assert!(same, "{what}");
                    kept += 1;
                } else if size > 1_020 {
                    assert!(!same, "{what}");
                    held += 1;
                    assert!(to_edge(at, up, side) < SLACK, "{what}");
                    let way = between(was, at);
                    assert!(way < to_edge(was, up, side) + SLACK, "{what}: {way:?}");
                }
            }
        }
        assert!(kept > 20 && held > 20, "{up} by {side}: {kept} {held}");
    }
}

#[test]
fn a_wrist_stops_at_66_degrees_up_and_30_to_the_side() {
    let limits = oval(66, 30, 15);
    for (around, up, side) in [(0, 66, 0), (90, 0, 30), (180, -66, 0), (270, 0, -30)] {
        let q = leaning(Angle::from_degrees(100), Angle::from_degrees(around), 40);
        let at = leans(clamped(&limits, q).0);
        assert!(between(at, whole(up, side)) < SLACK, "{around}: {at:?}");
    }
}

#[test]
fn a_flat_oval_lets_a_bone_swing_in_its_plane() {
    // A small lean to the side must not cost the lean up, as it would if the way back led to the middle.
    for side in [0, 1] {
        let limits = oval(66, side, 180);
        for lean in 0..66 {
            let around = Angle::from_degrees(3);
            let q = leaning(Angle::from_degrees(lean), around, 5);
            let at = leans(clamped(&limits, q).0);
            let up = Fx::from_int(lean).mul_sat(around.cos());
            assert!(
                (at.x - up).abs() < Fx::ratio(1, 3),
                "{side}, {lean}: {at:?}"
            );
            assert!(at.y.abs() < Fx::from_int(side) + SLACK, "{lean}: {at:?}");
            let flat = leaning(Angle::from_degrees(lean), Angle::ZERO, 5);
            assert!(clamped(&limits, flat).1, "{side}, {lean}");
        }
    }
}

#[test]
fn an_oval_as_wide_as_high_is_a_cone_and_a_free_one_is_free() {
    let cone = JointLimit3d::cone(Vec3Fx::X, 50, 20);
    let cone = JointLimits3d::new(&rig(), [(WRIST, cone)]).unwrap();
    let (round, free) = (oval(50, 50, 20), oval(180, 180, 180));
    for i in 0..400 {
        let around = Angle((i as u32).wrapping_mul(77_000_000));
        let q = leaning(Angle(i as u32 * 5_000_000), around, i - 200);
        let (a, b) = (clamped(&cone, q), clamped(&round, q));
        let off = a.0.angle_between(b.0).to_degrees_fx().abs();
        assert!(a.1 == b.1 && off < SLACK, "{i}: {off:?}");
        assert!(clamped(&free, q).1, "{i}");
    }
    for limits in [&round, &free, &oval(0, 0, 0), &oval(66, 0, 0)] {
        assert!(clamped(limits, QuatFx::IDENTITY).1);
    }
    // Straight back there is no side that was wanted, and any will do.
    let back = clamped(&oval(66, 30, 180), turn(Vec3Fx::Y, 180)).0;
    assert!(to_edge(leans(back), 66, 30) < SLACK);
}

#[test]
fn an_oval_can_be_about_another_direction() {
    let middle = turn(Vec3Fx::Z, 40);
    let limit = JointLimit3d::oval(Vec3Fx::X, 60, Vec3Fx::Z, 10, 180);
    let limit = limit.centered_on(middle.rotate(Vec3Fx::X));
    let limits = JointLimits3d::new(&rig(), [(WRIST, limit)]).unwrap();
    for (degrees, wanted) in [(-60, -20), (-10, -10), (90, 90), (130, 100)] {
        let at = leans(clamped(&limits, turn(Vec3Fx::Z, degrees)).0);
        assert!(between(at, whole(wanted, 0)) < SLACK, "{degrees}: {at:?}");
    }
}

#[test]
fn an_oval_without_a_side_is_refused_and_all_of_it_is_saved_and_hashed() {
    let limit = |side: Vec3Fx, up: i32, across: i32, twist: i32| {
        let oval = JointLimit3d::oval(Vec3Fx::X, up, side, across, twist);
        JointLimits3d::new(&rig(), [(WRIST, oval)])
    };
    for (side, problem) in [
        (Vec3Fx::ZERO, "has a limit about a direction of length 0"),
        (
            Vec3Fx::X.neg(),
            "has an oval whose side runs along its middle",
        ),
    ] {
        let bone = WRIST;
        assert_eq!(
            limit(side, 9, 5, 3),
            Err(Skel3dError::BadJoint { bone, problem })
        );
    }
    let hash = |limits: &JointLimits3d| {
        let text = serde_json::to_string(limits).unwrap();
        assert_eq!(
            &serde_json::from_str::<JointLimits3d>(&text).unwrap(),
            limits
        );
        let mut h = StateHasher::new();
        limits.hash_into(&mut h);
        h.finish()
    };
    let one = hash(&limit(Vec3Fx::Z, 9, 5, 3).unwrap());
    for other in [
        limit(Vec3Fx::Y, 9, 5, 3),
        limit(Vec3Fx::Z, 8, 5, 3),
        limit(Vec3Fx::Z, 9, 4, 3),
        limit(Vec3Fx::Z, 9, 5, 2),
    ] {
        assert_ne!(hash(&other.unwrap()), one);
    }
}
