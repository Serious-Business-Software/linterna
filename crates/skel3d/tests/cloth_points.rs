//! The points of a cloth go to where the animation has them, fall, and lose speed, at every tick rate (cloth contract, CLO-1,
//! CLO-8 to CLO-10 and CLO-22).

mod cloth_kit;

use cloth_kit::{LINK, apart, curtain, id, places, ring, saved_points, still, turned, units, vec};
use fixed::{Fx, StateHash, Vec3Fx};
use game::StateHasher;
use skel3d::{
    ClothFeel3d, ClothRig3d, ClothSheet3d, ClothState3d, ClothWorld3d, Pose3dEval, SkeletonData3d,
};

const RATES: [u32; 4] = [1, 30, 60, 1_000];

fn calm() -> ClothFeel3d {
    ClothFeel3d {
        gravity: Fx::ZERO,
        ..ClothFeel3d::cloak()
    }
}

fn made((rig, sheet): &(SkeletonData3d, ClothSheet3d), rate: u32) -> ClothRig3d {
    ClothRig3d::new(rig, rate, vec![sheet.clone()]).unwrap()
}

fn tick(cloth: &ClothRig3d, state: &mut ClothState3d, pose: &Pose3dEval) {
    cloth.step(state, still(), &mut pose.clone(), ClothWorld3d::default());
}

fn hash(state: &ClothState3d) -> StateHash {
    let mut h = StateHasher::new();
    state.hash_into(&mut h);
    h.finish()
}

/// Where the pose has the points of a sheet of `rows` rows.
fn goals(pose: &Pose3dEval, rows: u16, links: u16) -> Vec<[f64; 3]> {
    let row = |r: u16| {
        let starts = (0..links).map(move |k| units(pose.world_pos(id(r, k, links))));
        let last = id(r, links - 1, links);
        let tail = pose.world_rot(last).rotate(vec(0, -LINK, 0));
        starts.chain([units(pose.world_pos(last).add(tail))])
    };
    (0..rows).flat_map(row).collect()
}

#[test]
fn it_starts_where_the_animation_has_it() {
    let given = ring(6, 3, calm());
    let cloth = made(&given, 60);
    let mut pose = given.0.setup_pose_eval();
    pose.local[0].pos = vec(30, -20, 5);
    pose.local[0].rot = turned(vec(1, 2, 3), 40);
    let mut state = ClothState3d::new();
    for _ in 0..50 {
        tick(&cloth, &mut state, &pose);
        for (at, goal) in places(&state).iter().zip(goals(&pose, 6, 3)) {
            assert!(apart(*at, goal) < 1e-4, "{at:?} and not {goal:?}");
        }
    }
}

#[test]
fn a_pin_is_where_the_pose_has_it_and_the_hem_comes_late() {
    let given = curtain(3, 3, calm());
    let cloth = made(&given, 60);
    let mut pose = given.0.setup_pose_eval();
    let mut state = ClothState3d::new();
    tick(&cloth, &mut state, &pose);
    let mut late = 0.0;
    for x in 1..40 {
        pose.local[0].pos = vec(x, x / 2, 0);
        tick(&cloth, &mut state, &pose);
        let (at, goal) = (places(&state), goals(&pose, 3, 3));
        for pin in [0, 4, 8] {
            assert_eq!(at[pin], goal[pin]);
        }
        late = apart(at[3], goal[3]);
    }
    assert!(late > 0.05, "{late}");
    // It gets there in the end.
    for _ in 0..1_500 {
        tick(&cloth, &mut state, &pose);
    }
    assert!(apart(places(&state)[3], goals(&pose, 3, 3)[3]) < 0.03);
}

/// A ribbon of one bone, which the animation turns to the side after the first tick.
fn to_the_side(feel: ClothFeel3d, rate: u32, ticks: usize) -> Vec<f64> {
    let given = curtain(1, 1, feel);
    let cloth = made(&given, rate);
    let mut pose = given.0.setup_pose_eval();
    let mut state = ClothState3d::new();
    tick(&cloth, &mut state, &pose);
    pose.local[2].rot = turned(Vec3Fx::Z, 60);
    let goal = goals(&pose, 1, 1)[1];
    let mut left = vec![apart(places(&state)[1], goal)];
    for _ in 0..ticks {
        tick(&cloth, &mut state, &pose);
        left.push(apart(places(&state)[1], goal));
    }
    left
}

#[test]
fn the_strongest_pull_never_swings_up() {
    for rate in RATES {
        let feel = ClothFeel3d {
            hertz: [Fx::from_int(20); 2],
            damping: Fx::ZERO,
            ..calm()
        };
        let left = to_the_side(feel, rate, 3_000);
        let furthest = left[1..].iter().fold(0.0, |a: f64, b| a.max(*b));
        assert!(furthest <= left[0] + 1e-4, "{rate}: {furthest}");
        assert!(left[2_900..].iter().all(|l| *l < 0.02), "{rate}");
    }
}

#[test]
fn the_strongest_damping_never_turns_a_speed() {
    for rate in RATES {
        let feel = ClothFeel3d {
            hertz: [Fx::from_int(2); 2],
            damping: Fx::from_int(60),
            ..calm()
        };
        let left = to_the_side(feel, rate, 400);
        for pair in left.windows(2) {
            assert!(pair[1] <= pair[0] + 1e-4, "{rate}: {pair:?}");
        }
        assert!(left[400] < left[0] / 2.0, "{rate}: {}", left[400]);
    }
}

#[test]
fn more_damping_ends_a_swing_sooner() {
    let swing = |damping: i32| {
        let feel = ClothFeel3d {
            hertz: [Fx::ONE; 2],
            damping: Fx::from_int(damping),
            ..calm()
        };
        let left = to_the_side(feel, 60, 240);
        left[180..].iter().fold(0.0, |a: f64, b| a.max(*b))
    };
    let [none, some, more] = [0, 1, 4].map(swing);
    assert!(
        none > 2.0 * some && some > 2.0 * more,
        "{none} {some} {more}"
    );
}

#[test]
fn gravity_pulls_down_as_hard_at_every_rate() {
    // The animation holds the ribbon out to the side.
    let sunk = |gravity: i32, rate: u32| {
        let feel = ClothFeel3d {
            gravity: Fx::from_int(gravity),
            hertz: [Fx::ONE; 2],
            ..calm()
        };
        let given = curtain(1, 1, feel);
        let cloth = made(&given, rate);
        let mut pose = given.0.setup_pose_eval();
        pose.local[2].rot = turned(Vec3Fx::Z, 90);
        let mut state = ClothState3d::new();
        for _ in 0..rate * 6 {
            tick(&cloth, &mut state, &pose);
        }
        goals(&pose, 1, 1)[1][1] - places(&state)[1][1]
    };
    let [up, none, some, more] = [-3, 0, 3, 6].map(|g| sunk(g, 60));
    assert!(up < -0.05 && none.abs() < 1e-3 && some > 0.05 && more > some);
    // At 1,000 ticks a second gravity is 3 of the smallest units in a small step, so rounding shows,
    // and a cloth may stop this far from where it would end (CLO-23).
    for (rate, near) in [(30, 0.005), (120, 0.005), (240, 0.005), (1_000, 0.046)] {
        let other = sunk(3, rate);
        assert!((other - some).abs() < near, "{rate}: {other} and {some}");
    }
}

#[test]
fn a_run_goes_on_from_a_save() {
    let given = ring(5, 3, ClothFeel3d::cloak());
    let cloth = made(&given, 60);
    let mut pose = given.0.setup_pose_eval();
    let mut state = ClothState3d::new();
    let mut other = ClothState3d::new();
    let mut hashes = vec![hash(&state)];
    for t in 0..120 {
        pose.local[0].rot = turned(Vec3Fx::Y, t * 3);
        tick(&cloth, &mut state, &pose);
        if t == 60 {
            other = serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap();
            assert_eq!(other, state);
        } else if t > 60 {
            tick(&cloth, &mut other, &pose);
            assert_eq!(hash(&other), hash(&state));
        }
        assert!(!hashes.contains(&hash(&state)));
        hashes.push(hash(&state));
    }
    assert_eq!(saved_points(&state).len(), 5 * 4);
}

#[test]
fn a_state_of_another_cloth_starts_anew() {
    let (small, large) = (curtain(2, 2, calm()), curtain(3, 2, calm()));
    let mut state = ClothState3d::new();
    let mut pose = small.0.setup_pose_eval();
    pose.local[0].pos = vec(300, 0, 0);
    tick(&made(&small, 60), &mut state, &pose);
    let pose = large.0.setup_pose_eval();
    tick(&made(&large, 60), &mut state, &pose);
    let mut fresh = ClothState3d::new();
    tick(&made(&large, 60), &mut fresh, &pose);
    assert_eq!(state, fresh);
}
