//! A cloth comes to rest, goes on from a save, starts anew and is put elsewhere (cloth contract, CLO-22 to CLO-24 and CLO-26).

mod cloth_kit;

use cloth_kit::{apart, at, curtain, places, ring, rows_from, saved_points, still, turned, vec};
use fixed::{Fx, StateHash, Vec3Fx};
use game::StateHasher;
use game::d3::Pose3d;
use skel3d::{
    ClothFeel3d, ClothRig3d, ClothSheet3d, ClothState3d, ClothWorld3d, Pose3dEval, SkeletonData3d,
};

fn made(rig: &SkeletonData3d, sheets: &[ClothSheet3d], rate: u32) -> ClothRig3d {
    ClothRig3d::new(rig, rate, sheets.to_vec()).unwrap()
}

fn step(cloth: &ClothRig3d, state: &mut ClothState3d, root: Pose3d, pose: &Pose3dEval) {
    cloth.step(state, root, &mut pose.clone(), ClothWorld3d::default());
}

fn hash(state: &ClothState3d) -> StateHash {
    let mut h = StateHasher::new();
    state.hash_into(&mut h);
    h.finish()
}

fn no_speed(points: &[[i64; 6]]) -> bool {
    points.iter().all(|p| p[3..] == [0; 3])
}

/// Swings the cloth by a second of walking, then stands. Says after how many ticks of standing it was at rest, and checks that
/// it stays so to the bit.
fn come_to_rest(cloth: &ClothRig3d, state: &mut ClothState3d, pose: &Pose3dEval, rate: i32) -> i32 {
    for t in 0..rate {
        step(cloth, state, at(vec(0, 0, 200 * t / rate), 0), pose);
    }
    let there = at(vec(0, 0, 200), 0);
    let mut rests = || {
        let before = hash(state);
        step(cloth, state, there, pose);
        before == hash(state)
    };
    let after = (0..60 * rate).find(|_| rests());
    assert!((0..200).all(|_| rests()));
    assert!(no_speed(&saved_points(state)));
    after.expect("it never came to rest")
}

#[test]
fn it_comes_to_rest_to_the_bit_and_at_the_same_place_at_each_rate() {
    let (rig, sheet) = ring(8, 4, ClothFeel3d::cloak());
    let mut pose = rig.setup_pose_eval();
    // The animation holds the skirt out, so that gravity and the pull are against each other.
    for r in 0..8 {
        let bone = usize::from(cloth_kit::id(r, 0, 4).0);
        pose.local[bone].rot = turned(Vec3Fx::X, 15 + i32::from(r));
    }
    let hung = [30, 60, 120, 240].map(|rate| {
        let cloth = made(&rig, std::slice::from_ref(&sheet), rate);
        let mut state = ClothState3d::new();
        let after = come_to_rest(&cloth, &mut state, &pose, rate as i32);
        assert!(after > rate as i32 / 2, "{rate}: {after}");
        places(&state)
    });
    for other in &hung {
        for (a, b) in hung[1].iter().zip(other) {
            assert!(apart(*a, *b) < 0.05, "{a:?} {b:?}");
        }
    }
}

#[test]
fn it_wakes_when_the_root_or_a_pin_moves() {
    let (rig, sheet) = curtain(3, 3, ClothFeel3d::cloak());
    let cloth = made(&rig, &[sheet], 60);
    let pose = rig.setup_pose_eval();
    let mut state = ClothState3d::new();
    come_to_rest(&cloth, &mut state, &pose, 60);
    let there = at(vec(0, 0, 200), 0);
    let mut other = state.clone();
    step(&cloth, &mut other, at(vec(1, 0, 200), 0), &pose);
    assert!(!no_speed(&saved_points(&other)));
    let mut other = state.clone();
    step(&cloth, &mut other, at(vec(0, 0, 200), 1), &pose);
    assert!(!no_speed(&saved_points(&other)));
    // A pin that moves by the smallest step there is.
    let mut moved = pose.clone();
    moved.local[0].pos.x = Fx(1);
    let mut other = state.clone();
    step(&cloth, &mut other, there, &moved);
    assert_ne!(saved_points(&other), saved_points(&state));
    assert!(!no_speed(&saved_points(&other)));
    // Nothing moved.
    step(&cloth, &mut state, there, &pose);
    assert!(no_speed(&saved_points(&state)));
}

#[test]
fn one_sheet_rests_beside_one_that_swings() {
    let rig = rows_from(&[vec(0, 100, 0), vec(100, 100, 0)], 3);
    let strip = |r: u16| ClothSheet3d {
        rows: vec![cloth_kit::row(r, 3, Vec3Fx::Z)],
        closed: false,
        feel: ClothFeel3d::cloak(),
    };
    let cloth = made(&rig, &[strip(0), strip(1)], 60);
    let mut state = ClothState3d::new();
    let mut pose = rig.setup_pose_eval();
    for _ in 0..1_500 {
        step(&cloth, &mut state, still(), &pose);
    }
    let rest = saved_points(&state);
    assert!(no_speed(&rest));
    for t in 0..120 {
        pose.local[usize::from(cloth_kit::id(1, 0, 3).0)].rot = turned(Vec3Fx::Z, 10 + t % 40);
        step(&cloth, &mut state, still(), &pose);
        let now = saved_points(&state);
        assert_eq!(now[..4], rest[..4]);
        assert!(t == 0 || !no_speed(&now[4..]), "{t}");
    }
}

#[test]
fn a_run_goes_on_from_a_save_in_mid_swing() {
    let (rig, sheet) = ring(7, 4, ClothFeel3d::cloak());
    let cloth = made(&rig, &[sheet], 60);
    let pose = rig.setup_pose_eval();
    let walk = |t: i32| at(vec(t * 2, 0, t * 3), t * 5);
    let mut state = ClothState3d::new();
    for t in 0..40 {
        step(&cloth, &mut state, walk(t), &pose);
    }
    let text = serde_json::to_string(&state).unwrap();
    let mut other: ClothState3d = serde_json::from_str(&text).unwrap();
    assert_eq!(hash(&other), hash(&state));
    let rig_text = serde_json::to_string(&cloth).unwrap();
    let loaded: ClothRig3d = serde_json::from_str(&rig_text).unwrap();
    assert_eq!(loaded, cloth);
    for t in 40..200 {
        step(&cloth, &mut state, walk(t), &pose);
        step(&loaded, &mut other, walk(t), &pose);
        assert_eq!(hash(&other), hash(&state), "{t}");
    }
}

#[test]
fn a_reset_starts_anew() {
    let (rig, sheet) = ring(7, 4, ClothFeel3d::cloak());
    let cloth = made(&rig, &[sheet], 60);
    let pose = rig.setup_pose_eval();
    let mut state = ClothState3d::new();
    for t in 0..40 {
        step(&cloth, &mut state, at(vec(t * 3, 0, 0), t * 4), &pose);
    }
    state.reset();
    let mut fresh = ClothState3d::new();
    for t in 0..40 {
        let root = at(vec(-500, 0, t * 3), 0);
        step(&cloth, &mut state, root, &pose);
        step(&cloth, &mut fresh, root, &pose);
        assert_eq!(hash(&state), hash(&fresh), "{t}");
    }
}

#[test]
fn a_teleport_is_not_felt_and_the_swing_goes_on() {
    let (rig, sheet) = ring(7, 4, ClothFeel3d::cloak());
    let cloth = made(&rig, &[sheet], 60);
    let pose = rig.setup_pose_eval();
    let mut state = ClothState3d::new();
    for t in 0..40 {
        step(&cloth, &mut state, at(vec(0, 0, t * 3), 0), &pose);
    }
    let (here, there) = (at(vec(0, 0, 117), 0), at(vec(90_000, 50, -7_000), 0));
    let mut other = state.clone();
    other.teleport(there);
    assert_eq!(saved_points(&other), saved_points(&state));
    let mut far = state.clone();
    for t in 0..100 {
        step(&cloth, &mut state, here, &pose);
        step(&cloth, &mut other, there, &pose);
        step(&cloth, &mut far, there, &pose);
        assert_eq!(saved_points(&other), saved_points(&state));
        assert!(t > 0 || saved_points(&far) != saved_points(&state));
    }
    assert!(!no_speed(&saved_points(&state)));
}

#[test]
fn a_damaged_state_never_panics() {
    let (rig, sheet) = ring(6, 3, ClothFeel3d::cloak());
    let cloth = made(&rig, &[sheet], 60);
    let pose = rig.setup_pose_eval();
    let mut state = ClothState3d::new();
    for t in 0..20 {
        step(&cloth, &mut state, at(vec(t * 3, 0, 0), 0), &pose);
    }
    let good = serde_json::to_value(&state).unwrap();
    let wild = [i32::MAX, i32::MIN, 0, 1, -1, 1 << 30];
    for i in 0..18 {
        let mut bad = good.clone();
        for (p, point) in bad["points"].as_array_mut().unwrap().iter_mut().enumerate() {
            for c in 0..3 {
                point["at"][c] = wild[(i * 5 + p + c) % 6].into();
                point["speed"][c] = wild[(i + p * 7 + c * 2) % 6].into();
            }
        }
        let mut state: ClothState3d = serde_json::from_value(bad).unwrap();
        for t in 0..300 {
            step(&cloth, &mut state, at(vec(t, 0, 0), t), &pose);
            for p in places(&state) {
                assert!(p.iter().all(|c| c.abs() <= 32.0), "{p:?}");
            }
        }
        // It may hang wrong, but starts anew when it is told to.
        state.reset();
        let mut fresh = ClothState3d::new();
        step(&cloth, &mut state, still(), &pose);
        step(&cloth, &mut fresh, still(), &pose);
        assert_eq!(hash(&state), hash(&fresh));
    }
    // Too few points and too many: it starts anew.
    for count in [0, 5, 100] {
        let mut bad = good.clone();
        let one = bad["points"][0].clone();
        bad["points"].as_array_mut().unwrap().resize(count, one);
        let mut state: ClothState3d = serde_json::from_value(bad).unwrap();
        let mut fresh = ClothState3d::new();
        step(&cloth, &mut state, still(), &pose);
        step(&cloth, &mut fresh, still(), &pose);
        assert_eq!(hash(&state), hash(&fresh));
    }
}
