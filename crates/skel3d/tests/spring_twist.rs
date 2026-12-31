//! A tail, a ribbon or a loose sleeve comes late in its turning about its own length too, if it is told to.

use fixed::{Affine3, Angle, Fx, QuatFx, StateHash, Vec3Fx, WorldPos3};
use game::StateHasher;
use game::d3::Pose3d;
use skel3d::{
    Bone3dId, BoneData3d, Pose3dEval, SkeletonData3d, SpringBone3d, SpringRig3d, SpringState3d,
};

const LOOSE: usize = 1;

fn turn(axis: Vec3Fx, degrees: i32) -> QuatFx {
    QuatFx::from_axis_angle(axis, Angle::from_degrees(degrees))
}

/// Three bones along x, each half a unit long.
fn rig() -> SkeletonData3d {
    let bone = |i: usize| BoneData3d {
        name: format!("b{i}"),
        parent: i.checked_sub(1).map(|p| Bone3dId(p as u16)),
        rest_pos: Vec3Fx::new(Fx::ratio(1, 2), Fx::ZERO, Fx::ZERO),
        rest_rot: QuatFx::IDENTITY,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    };
    SkeletonData3d::new((0..3).map(bone).collect()).unwrap()
}

fn spring(max_twist: i32) -> SpringBone3d {
    SpringBone3d {
        damping: Fx::ratio(3, 10),
        max_angle: Angle::from_degrees(170),
        drag: Fx::ONE,
        max_twist: Angle::from_degrees(max_twist),
        ..SpringBone3d::new(Bone3dId(LOOSE as u16))
    }
}

/// Runs a clip of the bones and the character, and gives how each tick left the loose bone, seen from its clip.
fn run(spring: SpringBone3d, clip: impl Fn(i32) -> [QuatFx; 3]) -> Vec<QuatFx> {
    let rig = rig();
    let springs = SpringRig3d::new(&rig, 60, [spring]).unwrap();
    let mut state = SpringState3d::new();
    let tick = |tick: i32| {
        let [root, above, own] = clip(tick);
        let mut pose = rig.setup_pose_eval();
        (pose.local[0].rot, pose.local[LOOSE].rot) = (above, own);
        let pos = WorldPos3::ORIGIN;
        springs.step(&mut state, Pose3d { pos, rot: root }, &mut pose);
        if pose.local[LOOSE].rot == own {
            QuatFx::IDENTITY
        } else {
            own.conjugate().mul(pose.local[LOOSE].rot)
        }
    };
    (0..300).map(tick).collect()
}

const STILL: QuatFx = QuatFx::IDENTITY;

/// How far a turn goes about the bone's length, in degrees.
fn roll(q: QuatFx) -> Fx {
    let [x, _, _, w] = q.components_q30();
    Angle(Angle::atan2(Fx(x), Fx(w)).0 << 1).to_degrees_fx()
}

/// Turns by 90 degrees about its length within 10 ticks.
fn wring(tick: i32) -> QuatFx {
    turn(Vec3Fx::X, tick.clamp(0, 10) * 9)
}

#[test]
fn a_bone_rolls_late_swings_past_and_comes_to_rest() {
    let rolls: Vec<_> = run(spring(170), |t| [STILL, STILL, wring(t)]);
    let least = rolls.iter().map(|&q| roll(q)).min().unwrap();
    let most = rolls.iter().map(|&q| roll(q)).max().unwrap();
    // A steady 540 degrees a second would leave it 25 degrees behind.
    assert!(
        least < Fx::from_int(-25),
        "it does not come late: {least:?}"
    );
    assert!(most > Fx::from_int(10), "it does not swing past: {most:?}");
    assert_eq!(rolls[299], STILL);
    // About its length and no other way.
    for q in &rolls {
        assert!(q.rotate(Vec3Fx::X).sub_sat(Vec3Fx::X).length() < Fx::ratio(1, 1000));
    }
}

#[test]
fn a_roll_keeps_to_its_bound_and_without_one_it_is_that_of_the_clip() {
    let held = run(spring(20), |t| [STILL, STILL, wring(t)]);
    let furthest = held.iter().map(|&q| roll(q).abs()).max().unwrap();
    assert!(
        (furthest - Fx::from_int(20)).abs() < Fx::ratio(1, 50),
        "{furthest:?}"
    );
    let none = run(spring(0), |t| [STILL, STILL, wring(t)]);
    assert!(none.iter().all(|&q| q == STILL));
    assert_eq!(SpringBone3d::new(Bone3dId(0)).max_twist, Angle::ZERO);
}

#[test]
fn a_roll_of_what_is_above_counts_by_its_share() {
    let last = |spring, clip: &dyn Fn(i32) -> [QuatFx; 3]| roll(run(spring, clip)[239]);
    let steady = |t: i32| turn(Vec3Fx::X, t * 2);
    let own = last(spring(90), &|t| [STILL, STILL, steady(t)]);
    assert!(own < Fx::from_int(-2), "{own:?}");
    for (share, part) in [(Fx::ONE, Fx::ONE), (Fx::ratio(1, 2), Fx::ratio(1, 2))] {
        let by_arm = SpringBone3d {
            parent_drag: share,
            ..spring(90)
        };
        let arm = last(by_arm, &|t| [STILL, steady(t), STILL]);
        let by_root = SpringBone3d {
            drag: share,
            ..spring(90)
        };
        let root = last(by_root, &|t| [steady(t), STILL, STILL]);
        for is in [arm, root] {
            let off = (is - own.mul_sat(part)).abs();
            assert!(off < Fx::ratio(1, 20), "{share:?}: {is:?} of {own:?}");
        }
    }
    let deaf = SpringBone3d {
        parent_drag: Fx::ZERO,
        drag: Fx::ZERO,
        ..spring(90)
    };
    let all = run(deaf, |t| {
        [
            steady(t),
            turn(Vec3Fx::new(Fx::ONE, Fx::ONE, Fx::ZERO), t * 3),
            STILL,
        ]
    });
    assert!(all.iter().all(|&q| q == STILL));
}

#[test]
fn a_bone_that_only_swings_does_not_roll() {
    let swung = |max_twist| {
        run(spring(max_twist), |t| {
            [STILL, STILL, turn(Vec3Fx::Z, t.min(20) * 3)]
        })
    };
    for (tick, (with, without)) in swung(90).into_iter().zip(swung(0)).enumerate() {
        assert!(roll(with).abs() < Fx::ratio(1, 20), "{tick}");
        let off = with.angle_between(without).to_degrees_fx().abs();
        assert!(off < Fx::ratio(1, 20), "{tick}: {off:?}");
    }
}

fn hash(write: impl Fn(&mut StateHasher)) -> StateHash {
    let mut h = StateHasher::new();
    write(&mut h);
    h.finish()
}

#[test]
fn a_roll_is_saved_and_hashed_and_a_damaged_one_does_no_harm() {
    let rig = rig();
    let springs = SpringRig3d::new(&rig, 60, [spring(60)]).unwrap();
    let still = Pose3d {
        pos: WorldPos3::ORIGIN,
        rot: STILL,
    };
    let step = |state: &mut SpringState3d, tick: i32| -> Pose3dEval {
        let mut pose = rig.setup_pose_eval();
        pose.local[LOOSE].rot = wring(tick);
        springs.step(state, still, &mut pose);
        pose
    };
    let mut state = SpringState3d::new();
    for tick in 0..8 {
        step(&mut state, tick);
    }
    let text = serde_json::to_string(&(&springs, &state)).unwrap();
    let (again, mut back): (SpringRig3d, SpringState3d) = serde_json::from_str(&text).unwrap();
    assert_eq!((&again, &back), (&springs, &state));
    let saved = serde_json::to_value(&state).unwrap();
    for tick in 8..30 {
        assert_eq!(step(&mut state, tick), step(&mut back, tick));
        assert_eq!(hash(|h| state.hash_into(h)), hash(|h| back.hash_into(h)));
    }

    let load = |value| serde_json::from_value::<SpringState3d>(value).unwrap();
    let whole = hash(|h| load(saved.clone()).hash_into(h));
    for part in ["off", "speed"] {
        let mut other = saved.clone();
        let was = other["rolls"][0][part].as_i64().unwrap();
        assert_ne!(was, 0, "{part}");
        other["rolls"][0][part] = (was ^ 1).into();
        assert_ne!(hash(|h| load(other.clone()).hash_into(h)), whole, "{part}");
        for bad in [i32::MIN, i32::MAX] {
            other["rolls"][0][part] = bad.into();
            other["rolls"][0]["was"] = serde_json::json!([bad, bad, 0, bad]);
            let mut broken = load(other.clone());
            for tick in 0..300 {
                step(&mut broken, tick);
            }
            assert_eq!(step(&mut broken, 300).local[LOOSE].rot, wring(300));
        }
    }
    let mut old = saved.clone();
    old.as_object_mut().unwrap().remove("rolls");
    assert_eq!(
        step(&mut load(old), 30),
        step(&mut SpringState3d::new(), 30)
    );

    let rig_hash = |s: SpringBone3d| {
        let made = SpringRig3d::new(&rig, 60, [s]).unwrap();
        hash(|h| made.hash_into(h))
    };
    let share = SpringBone3d {
        parent_drag: Fx::ratio(1, 2),
        ..spring(0)
    };
    let twist = SpringBone3d {
        max_twist: Angle(Fx::ratio(1, 2).0 as u32),
        ..spring(0)
    };
    assert_ne!(rig_hash(spring(60)), rig_hash(spring(0)));
    assert_ne!(rig_hash(share), rig_hash(twist));
}
