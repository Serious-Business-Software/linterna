//! Springs with any settings stay in bounds, and a run is the same twice and across a save.

use fixed::{Affine3, Angle, Fx, QuatFx, StateHash, Vec3Fx, WorldPos3};
use game::StateHasher;
use game::d3::Pose3d;
use serde_json::Value;
use skel3d::{
    Bone3dId, BoneData3d, JointLimits3d, Pose3dEval, Skeleton3d, SkeletonData3d, SpringBone3d,
    SpringRig3d, SpringState3d,
};

const LOWEST: Fx = Fx(i32::MIN);
const HIGHEST: Fx = Fx(i32::MAX);

fn turn(axis: Vec3Fx, degrees: i32) -> QuatFx {
    QuatFx::from_axis_angle(axis, Angle::from_degrees(degrees))
}

/// `chains` rows of three that hang on one bone, some with bones of a hair's breadth and some of 40 units.
fn rig(chains: usize) -> SkeletonData3d {
    let bone = |i: usize| {
        let length = [Fx::ratio(1, 2), Fx(60), Fx::from_int(40)][i / 3 % 3];
        BoneData3d {
            name: format!("b{i}"),
            parent: i
                .checked_sub(1)
                .map(|p| Bone3dId(if p % 3 == 0 { 0 } else { p as u16 })),
            rest_pos: Vec3Fx::new(length, Fx(length.0 / 3), Fx::ZERO),
            rest_rot: QuatFx::IDENTITY,
            rest_scale: Vec3Fx::ONE,
            inverse_bind: Affine3::IDENTITY,
        }
    };
    SkeletonData3d::new((0..=chains * 3).map(bone).collect()).unwrap()
}

/// Every way to put the extremes together, three to a chain.
fn extremes() -> Vec<SpringBone3d> {
    let mut all = Vec::new();
    for hertz in [LOWEST, Fx::from_int(3), HIGHEST] {
        for damping in [LOWEST, Fx::ONE, HIGHEST] {
            for gravity in [LOWEST, HIGHEST] {
                for (max_angle, drag) in [
                    (Angle(u32::MAX), HIGHEST),
                    (Angle::from_degrees(60), HIGHEST),
                    (Angle::ZERO, LOWEST),
                ] {
                    all.push(SpringBone3d {
                        hertz,
                        damping,
                        gravity,
                        max_angle,
                        drag,
                        ..SpringBone3d::new(Bone3dId(all.len() as u16 + 1))
                    });
                }
            }
        }
    }
    all
}

/// A clip and a character that jump about.
fn wild(rig: &SkeletonData3d, tick: i32) -> (Pose3d, Pose3dEval) {
    let mut pose = rig.setup_pose_eval();
    let axis = Vec3Fx::new(Fx(tick % 7 - 3), Fx(tick % 5 - 2), Fx::ONE);
    pose.local[0].rot = turn(axis, tick * 97 % 360);
    let far = if tick % 3 == 0 { 9_000 } else { -3 };
    let pos = Vec3Fx::new(
        Fx::from_int(far),
        Fx::from_int(tick % 11),
        Fx(tick * 12_345),
    );
    let root = Pose3d {
        pos: WorldPos3::ORIGIN.offset(pos),
        rot: turn(Vec3Fx::Y, tick * 41 % 360),
    };
    (root, pose)
}

fn hash(state: &SpringState3d, pose: &Pose3dEval) -> StateHash {
    let mut h = StateHasher::new();
    state.hash_into(&mut h);
    let mut body = Skeleton3d::new();
    body.set_pose_override(Some(pose.clone()));
    body.hash_into(&mut h);
    h.finish()
}

fn largest(points: &Value, field: &str) -> i64 {
    let all = points.as_array().unwrap().iter();
    all.flat_map(|p| p[field].as_array().unwrap())
        .map(|c| c.as_i64().unwrap().abs())
        .max()
        .unwrap()
}

#[test]
fn extreme_settings_do_not_blow_up_in_10_000_ticks() {
    let springs = extremes();
    let rig = rig(springs.len() / 3);
    // Settings of 0 degrees and no drag: they must do nothing, whatever the rest is.
    let stiff: Vec<usize> = (1..=springs.len())
        .filter(|&i| springs[i - 1].max_angle == Angle::ZERO)
        .collect();
    let slack = Fx::from_int(60) + Fx::ratio(1, 20);
    for (rate, ticks) in [(1, 500), (u32::MAX, 500), (60, 10_000)] {
        let made = SpringRig3d::new(&rig, rate, springs.clone()).unwrap();
        let mut state = SpringState3d::new();
        for tick in 0..ticks {
            let (root, mut pose) = wild(&rig, tick);
            let clip = pose.clone();
            made.step(&mut state, root, &mut pose);
            if tick % 50 != 0 {
                continue;
            }
            for (s, (is, was)) in springs
                .iter()
                .zip(pose.local[1..].iter().zip(&clip.local[1..]))
            {
                assert_eq!(is.pos, was.pos);
                let q = is.rot.components_q30().map(i64::from);
                let norm: i64 = q.iter().map(|c| (c * c) >> 30).sum();
                assert!((norm - (1 << 30)).abs() < 64, "{tick} {s:?}: {q:?}");
                let off = is.rot.angle_between(was.rot).to_degrees_fx().abs();
                let bounded = s.max_angle == Angle::from_degrees(60);
                assert!(!bounded || off < slack, "{tick} {s:?}: {off:?}");
            }
            assert!(stiff.iter().all(|&i| {
                pose.local[i].rot.angle_between(clip.local[i].rot) < Angle::from_degrees(1)
            }));
        }
        let saved = serde_json::to_value(&state).unwrap();
        assert!(largest(&saved["points"], "dir") <= (1 << 30) + 2);

        if rate != 60 {
            continue;
        }

        // Left alone, all of them calm down. The slowest have a swing of ten seconds and hardly any damping.
        let (root, clip) = wild(&rig, 0);
        let mut after = |ticks: i32| {
            let mut pose = clip.clone();
            for _ in 0..ticks {
                pose = clip.clone();
                made.step(&mut state, root, &mut pose);
            }
            pose
        };
        let (one, next) = (after(3_000), after(1));
        for (s, (a, b)) in springs
            .iter()
            .zip(one.local[1..].iter().zip(&next.local[1..]))
        {
            let moved = a.rot.angle_between(b.rot).to_degrees_fx();
            assert!(moved < Fx::ONE, "{s:?} still moves by {moved:?} a tick");
        }
    }
}

/// Ordinary springs on ordinary bones, moved wildly: the hash of each tick, going through a save before tick `save`.
fn run(save: Option<i32>) -> Vec<StateHash> {
    let rig = rig(4);
    let heavy = |bone| SpringBone3d {
        gravity: Fx::from_int(9),
        ..SpringBone3d::new(Bone3dId(bone))
    };
    let mut springs = SpringRig3d::new(&rig, 60, (1..=12).map(heavy)).unwrap();
    let mut state = SpringState3d::new();
    let mut hashes = Vec::new();
    for tick in 0..300 {
        if save == Some(tick) {
            let text = serde_json::to_string(&(&springs, &state)).unwrap();
            let back: (SpringRig3d, SpringState3d) = serde_json::from_str(&text).unwrap();
            assert_eq!(back, (springs, state));
            (springs, state) = back;
        }
        let mut pose = rig.setup_pose_eval();
        pose.local[0].rot = turn(Vec3Fx::Z, (tick * 7) % 90);
        let root = Pose3d {
            pos: WorldPos3::ORIGIN.offset(Vec3Fx::new(Fx(tick * 4_000), Fx::ZERO, Fx::ZERO)),
            rot: turn(Vec3Fx::Y, tick / 2),
        };
        springs.step(&mut state, root, &mut pose);
        hashes.push(hash(&state, &pose));
    }
    hashes
}

#[test]
fn a_run_is_the_same_twice_and_across_a_save_in_mid_swing() {
    let first = run(None);
    assert!(first.windows(2).all(|w| w[0] != w[1]), "it stands still");
    assert_eq!(run(None), first);
    for tick in [1, 57, 200] {
        assert_eq!(run(Some(tick)), first, "saved before tick {tick}");
    }
}

#[test]
fn a_run_has_the_hash_that_it_has_on_every_machine() {
    let last = *run(None).last().unwrap();
    let pinned = StateHash {
        a: 1635303468,
        b: 271162279,
    };
    assert_eq!(last, pinned);
}

#[test]
fn all_of_the_state_is_in_its_hash() {
    let rig = rig(1);
    let springs = SpringRig3d::new(&rig, 60, [SpringBone3d::new(Bone3dId(1))]).unwrap();
    let mut state = SpringState3d::new();
    for tick in 0..5 {
        let (root, mut pose) = wild(&rig, tick);
        springs.step(&mut state, root, &mut pose);
    }
    let of = |state: &SpringState3d| {
        let mut h = StateHasher::new();
        state.hash_into(&mut h);
        h.finish()
    };
    let saved = serde_json::to_value(&state).unwrap();
    let paths = [
        "/root_pos/chunk/0",
        "/root_pos/local/2",
        "/points/0/dir/0",
        "/points/0/dir/2",
        "/points/0/speed/1",
        "/points/0/start/2",
    ];
    for path in paths {
        let mut other = saved.clone();
        let number = other.pointer_mut(path).unwrap();
        *number = (number.as_i64().unwrap() ^ 1).into();
        let other: SpringState3d = serde_json::from_value(other).unwrap();
        assert_ne!(of(&other), of(&state), "{path}");
    }
    let mut again = state.clone();
    again.reset();
    assert_ne!(of(&again), of(&state));
}

#[test]
fn a_damaged_save_is_no_trouble() {
    let rig = rig(2);
    let springs = SpringRig3d::new(&rig, 60, (1..=6).map(|b| SpringBone3d::new(Bone3dId(b))));
    let springs = springs.unwrap();
    let mut state = SpringState3d::new();
    let (root, mut pose) = wild(&rig, 1);
    springs.step(&mut state, root, &mut pose);
    let saved = serde_json::to_value((&springs, &state)).unwrap();
    for bad in [i32::MIN, -1, 0, i32::MAX] {
        let mut other = saved.clone();
        for p in other[1]["points"].as_array_mut().unwrap() {
            for field in ["dir", "speed", "start"] {
                p[field] = serde_json::json!([bad, bad, bad]);
            }
        }
        for s in other[0]["springs"].as_array_mut().unwrap() {
            (s["out"], s["tick"]) = (
                serde_json::json!([bad, bad, bad]),
                serde_json::json!([bad, bad, bad, bad]),
            );
            (s["length"], s["sag"]) = (bad.into(), (i64::from(bad) << 32).into());
            s["drag"] = bad.into();
        }
        let (springs, mut state): (SpringRig3d, SpringState3d) =
            serde_json::from_value(other).unwrap();
        for tick in 0..20 {
            let (root, mut pose) = wild(&rig, tick);
            springs.step(&mut state, root, &mut pose);
        }
    }
    // Points for another number of springs start again.
    let mut fewer = saved.clone();
    fewer[1]["points"].as_array_mut().unwrap().pop();
    let (_, mut fewer): (SpringRig3d, SpringState3d) = serde_json::from_value(fewer).unwrap();
    let (root, clip) = wild(&rig, 2);
    let [mut a, mut b] = [clip.clone(), clip];
    springs.step(&mut fewer, root, &mut a);
    springs.step(&mut SpringState3d::new(), root, &mut b);
    assert_eq!(a, b);
}

#[test]
fn without_springs_and_limits_a_pose_is_left_alone() {
    let rig = rig(2);
    let none = SpringRig3d::new(&rig, 60, []).unwrap();
    let mut state = SpringState3d::new();
    for tick in 0..10 {
        let (root, clip) = wild(&rig, tick);
        let mut pose = clip.clone();
        none.step(&mut state, root, &mut pose);
        JointLimits3d::default().clamp(&rig, &mut pose);
        assert_eq!(pose, clip);
    }
}
