//! A finger can be told to feel little or nothing of the arm that carries it, and still swing after its own curl.

use fixed::{Affine3, Angle, Fx, QuatFx, StateHash, Vec3Fx, WorldPos3};
use game::StateHasher;
use game::d3::Pose3d;
use skel3d::{
    Bone3dId, BoneData3d, Pose3dEval, SkeletonData3d, SpringBone3d, SpringRig3d, SpringState3d,
};

const FINGER: usize = 2;

fn turn(axis: Vec3Fx, degrees: i32) -> QuatFx {
    QuatFx::from_axis_angle(axis, Angle::from_degrees(degrees))
}

/// An arm, a hand and two joints of a finger along x, each half a unit long.
fn arm() -> SkeletonData3d {
    let bone = |i: usize| BoneData3d {
        name: format!("b{i}"),
        parent: i.checked_sub(1).map(|p| Bone3dId(p as u16)),
        rest_pos: Vec3Fx::new(Fx::ratio(1, 2), Fx::ZERO, Fx::ZERO),
        rest_rot: QuatFx::IDENTITY,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    };
    SkeletonData3d::new((0..4).map(bone).collect()).unwrap()
}

fn spring(bone: usize, parent_drag: Fx) -> SpringBone3d {
    SpringBone3d {
        damping: Fx::ratio(3, 10),
        max_angle: Angle::from_degrees(170),
        drag: Fx::ONE,
        parent_drag,
        ..SpringBone3d::new(Bone3dId(bone as u16))
    }
}

fn still() -> Pose3d {
    Pose3d {
        pos: WorldPos3::ORIGIN,
        rot: QuatFx::IDENTITY,
    }
}

/// The clip: from tick 10 on the arm flies up and turns within half a second, and at tick 60 it comes back at once.
fn strike(rig: &SkeletonData3d, tick: i32) -> Pose3dEval {
    let mut pose = rig.setup_pose_eval();
    let on = (tick - 10).clamp(0, 30) * i32::from(tick < 60);
    pose.local[0].rot = turn(Vec3Fx::Z, on * 4).mul(turn(Vec3Fx::X, on * 3));
    pose.local[0].pos.y = Fx::ratio(on, 30);
    pose
}

/// Runs the clip with the finger curled by `curl` degrees from tick 20 on, and gives every pose.
fn run(springs: &[SpringBone3d], curl: i32, moving: bool) -> Vec<Pose3dEval> {
    let rig = arm();
    let springs = SpringRig3d::new(&rig, 60, springs.iter().copied()).unwrap();
    let mut state = SpringState3d::new();
    let pose = |tick: i32| {
        let mut pose = strike(&rig, if moving { tick } else { 0 });
        if tick >= 20 {
            pose.local[FINGER].rot = turn(Vec3Fx::Z, curl);
        }
        springs.step(&mut state, still(), &mut pose);
        pose
    };
    (0..200).map(pose).collect()
}

fn apart(a: QuatFx, b: QuatFx) -> Fx {
    a.angle_between(b).to_degrees_fx().abs()
}

/// The furthest that a bone gets from its clip, in degrees.
fn furthest(poses: &[Pose3dEval], bone: usize) -> Fx {
    let off = |p: &Pose3dEval| apart(p.local[bone].rot, QuatFx::IDENTITY);
    poses.iter().map(off).max().unwrap()
}

#[test]
fn a_finger_trails_the_arm_as_much_as_it_is_told_to() {
    let trails = |share: Fx| {
        let poses = run(&[spring(FINGER, share)], 0, true);
        furthest(&poses, FINGER)
    };
    let all = trails(Fx::ONE);
    assert!(all > Fx::from_int(40), "{all:?}");
    let (some, half) = (trails(Fx::ratio(1, 4)), trails(Fx::ratio(1, 2)));
    assert!(some > Fx::from_int(5) && some < half, "{some:?} {half:?}");
    assert!(half < all, "{half:?} {all:?}");
    // Nothing of it leaves the clip as it is, bit for bit.
    let rig = arm();
    let poses = run(&[spring(FINGER, Fx::ZERO)], 0, true);
    for (tick, pose) in (0..).zip(&poses) {
        assert_eq!(*pose, strike(&rig, tick), "{tick}");
    }
}

/// How far a finger ends up behind an arm that turns by 2 degrees a tick, or one that rises by a unit a second.
fn behind(share: Fx, turns: bool) -> Fx {
    let rig = arm();
    let springs = SpringRig3d::new(&rig, 60, [spring(FINGER, share)]).unwrap();
    let (mut state, mut pose) = (SpringState3d::new(), rig.setup_pose_eval());
    for tick in 0..240 {
        pose = rig.setup_pose_eval();
        if turns {
            pose.local[0].rot = turn(Vec3Fx::Z, tick * 2);
        } else {
            pose.local[0].pos.y = Fx::ratio(tick, 60);
        }
        springs.step(&mut state, still(), &mut pose);
    }
    apart(pose.local[FINGER].rot, QuatFx::IDENTITY)
}

#[test]
fn a_steady_arm_leaves_a_finger_behind_in_proportion() {
    for turns in [true, false] {
        let all = behind(Fx::ONE, turns);
        assert!(all > Fx::from_int(2), "{turns}: {all:?}");
        for share in [Fx::ratio(3, 4), Fx::ratio(1, 2), Fx::ratio(1, 4)] {
            let (is, wanted) = (behind(share, turns), all.mul_sat(share));
            let off = (is - wanted).abs();
            assert!(off < Fx::ratio(1, 6), "{turns}: {is:?}, not {wanted:?}");
        }
    }
}

#[test]
fn a_finger_swings_after_its_own_curl_whatever_the_arm_does() {
    let spring = [spring(FINGER, Fx::ZERO)];
    let (still, moving) = (run(&spring, 50, false), run(&spring, 50, true));
    let past = furthest(&moving, FINGER);
    assert!(past > Fx::from_int(60), "it does not swing: {past:?}");
    for (tick, (a, b)) in still.iter().zip(&moving).enumerate() {
        let off = apart(a.local[FINGER].rot, b.local[FINGER].rot);
        assert!(off < Fx::ratio(1, 20), "{tick}: {off:?}");
    }
    assert_eq!(moving[199].local[FINGER].rot, turn(Vec3Fx::Z, 50));
}

#[test]
fn a_loose_hand_takes_its_fingers_along_in_one_piece() {
    let hand = |share: Fx| {
        let all = [spring(1, Fx::ONE), spring(2, share), spring(3, share)];
        run(&all, 0, true)
    };
    let (one_piece, loose) = (hand(Fx::ZERO), hand(Fx::ONE));
    assert!(furthest(&one_piece, 1) > Fx::from_int(30));
    for finger in [2, 3] {
        assert!(furthest(&loose, finger) > Fx::from_int(15));
        assert!(
            one_piece
                .iter()
                .all(|p| p.local[finger].rot == QuatFx::IDENTITY)
        );
    }
}

fn hash(write: impl Fn(&mut StateHasher)) -> StateHash {
    let mut h = StateHasher::new();
    write(&mut h);
    h.finish()
}

#[test]
fn a_run_with_a_share_is_the_same_across_a_save_and_all_of_it_is_hashed() {
    let rig = arm();
    let given = [spring(1, Fx::ONE), spring(2, Fx::ratio(1, 3))];
    let springs = SpringRig3d::new(&rig, 60, given).unwrap();
    let step = |state: &mut SpringState3d, tick: i32| {
        let mut pose = strike(&rig, tick);
        springs.step(state, still(), &mut pose);
        pose
    };
    let mut state = SpringState3d::new();
    for tick in 0..25 {
        step(&mut state, tick);
    }
    let text = serde_json::to_string(&(&springs, &state)).unwrap();
    let (again, mut back): (SpringRig3d, SpringState3d) = serde_json::from_str(&text).unwrap();
    assert_eq!((&again, &back), (&springs, &state));
    for tick in 25..50 {
        assert_eq!(step(&mut state, tick), step(&mut back, tick));
        assert_eq!(hash(|h| state.hash_into(h)), hash(|h| back.hash_into(h)));
    }

    // The rotation above each spring is a part of the state.
    let saved = serde_json::to_value(&state).unwrap();
    assert_eq!(saved["above"].as_array().unwrap().len(), 2);
    let mut other = saved.clone();
    other["above"][1][0] = (saved["above"][1][0].as_i64().unwrap() ^ 1).into();
    let other: SpringState3d = serde_json::from_value(other).unwrap();
    assert_ne!(hash(|h| other.hash_into(h)), hash(|h| state.hash_into(h)));

    // A state without it, or with too little of it, starts again. Any numbers in it do no harm.
    for above in [
        serde_json::json!([]),
        serde_json::json!([[0, 0, 0, 1 << 30]]),
    ] {
        let mut old = saved.clone();
        old["above"] = above;
        let mut old: SpringState3d = serde_json::from_value(old).unwrap();
        assert_eq!(step(&mut old, 30), step(&mut SpringState3d::new(), 30));
    }
    for bad in [i32::MIN, -1, 0, i32::MAX] {
        let mut broken = saved.clone();
        broken["above"] = serde_json::json!([[bad, bad, bad, bad], [bad, 0, bad, 0]]);
        let mut broken: SpringState3d = serde_json::from_value(broken).unwrap();
        for tick in 0..20 {
            step(&mut broken, tick);
        }
    }
}

#[test]
fn a_share_is_brought_into_its_range_and_springs_without_one_are_as_they_were() {
    let rig = arm();
    let made = |share: Fx| SpringRig3d::new(&rig, 60, [spring(FINGER, share)]).unwrap();
    assert_eq!(made(Fx(i32::MAX)), made(Fx::ONE));
    assert_eq!(made(Fx(i32::MIN)), made(Fx::ZERO));
    let of = |springs: &SpringRig3d| hash(|h| springs.hash_into(h));
    assert_ne!(of(&made(Fx::ZERO)), of(&made(Fx::ONE)));
    assert_ne!(of(&made(Fx::ZERO)), of(&made(Fx::ratio(1, 2))));
    // As they were before there was a share.
    assert_eq!(SpringBone3d::new(Bone3dId(1)).parent_drag, Fx::ONE);
    assert_eq!(
        of(&made(Fx::ONE)),
        StateHash {
            a: 2370611552,
            b: 2512758469
        }
    );
    let mut old = serde_json::to_value(spring(FINGER, Fx::ONE)).unwrap();
    old.as_object_mut().unwrap().remove("parent_drag");
    let old: SpringBone3d = serde_json::from_value(old).unwrap();
    assert_eq!(old, spring(FINGER, Fx::ONE));
}
