//! How far a bone of a cloth swings from where the animation has it (cloth contract, CLO-34).

mod cloth_kit;

use cloth_kit::{curtain, id, places, still, turned, vec};
use fixed::{Angle, Fx, StateHash, Vec3Fx};
use game::StateHasher;
use skel3d::{ClothFeel3d, ClothRig3d, ClothState3d, ClothWorld3d, Wind3d};

/// Nothing moves it but the wind and its bounds.
fn loose(swing: Angle) -> ClothFeel3d {
    ClothFeel3d {
        hertz: [Fx::ZERO; 2],
        gravity: Fx::ZERO,
        back: [Fx::from_int(32); 2],
        bend: Angle::HALF_TURN,
        swing,
        ..ClothFeel3d::cloak()
    }
}

/// How far each bone of the first row is from straight down, in degrees.
fn from_plumb(state: &ClothState3d) -> Vec<f64> {
    let bone = |p: &[[f64; 3]]| {
        let way = [0, 1, 2].map(|i| p[1][i] - p[0][i]);
        way[0].hypot(way[2]).atan2(-way[1]).to_degrees()
    };
    places(state).windows(2).map(bone).collect()
}

/// A ribbon of three bones that hangs straight down in the animation, after 600 ticks in this wind.
fn blown(feel: ClothFeel3d, push: Vec3Fx) -> ClothState3d {
    let (rig, sheet) = curtain(1, 3, feel);
    let cloth = ClothRig3d::new(&rig, 60, vec![sheet]).unwrap();
    let mut state = ClothState3d::new();
    let world = ClothWorld3d {
        wind: Wind3d::steady(push),
        ..ClothWorld3d::default()
    };
    for _ in 0..600 {
        cloth.step(&mut state, still(), &mut rig.setup_pose_eval(), world);
    }
    state
}

#[test]
fn a_wind_from_below_takes_each_bone_to_the_bound_and_no_further() {
    let up = vec(200, 2_000, 100);
    for degrees in [30, 90, 130] {
        let swung = from_plumb(&blown(loose(Angle::from_degrees(degrees)), up));
        for angle in &swung {
            let off = angle - f64::from(degrees);
            assert!(off.abs() < 2.0, "{degrees}: {swung:?}");
        }
    }
    // Half a turn is no bound.
    let free = from_plumb(&blown(loose(Angle::HALF_TURN), up));
    assert!(free.iter().all(|angle| *angle > 165.0), "{free:?}");
}

#[test]
fn it_stays_on_the_side_where_it_is() {
    let state = blown(loose(Angle::from_degrees(90)), vec(-1_000, 2_000, 0));
    let hem = places(&state)[3];
    assert!(hem[0] < -0.8 && hem[2].abs() < 0.01, "{hem:?}");
}

#[test]
fn what_points_straight_against_the_animation_comes_back_on_the_outside() {
    for (out, side) in [(Vec3Fx::Z, 1.0), (Vec3Fx::Z.neg(), -1.0)] {
        for (swing, held) in [(90, true), (180, false)] {
            let (rig, mut sheet) = curtain(1, 3, loose(Angle::from_degrees(swing)));
            sheet.rows[0].out = out;
            let cloth = ClothRig3d::new(&rig, 60, vec![sheet]).unwrap();
            let mut state = ClothState3d::new();
            for t in 0..120 {
                let mut pose = rig.setup_pose_eval();
                if t == 0 {
                    // The animation begins with the row held up.
                    pose.local[usize::from(id(0, 0, 3).0)].rot = turned(Vec3Fx::X, 180);
                }
                cloth.step(&mut state, still(), &mut pose, ClothWorld3d::default());
            }
            let hem = places(&state)[3];
            if held {
                assert!(hem[2] * side > 0.1 && hem[1] < 1.1, "{hem:?}");
            } else {
                assert!(hem[2].abs() < 0.01 && hem[1] > 1.8, "{hem:?}");
            }
        }
    }
}

#[test]
fn back_holds_beside_it() {
    let feel = ClothFeel3d {
        back: [Fx::ratio(1, 20), Fx::ratio(1, 50)],
        ..loose(Angle::from_degrees(100))
    };
    let state = blown(feel, vec(0, 2_000, -1_000));
    for (p, back) in places(&state)[1..].iter().zip([0.07, 0.09, 0.11]) {
        assert!(p[2] > -back - 1e-3, "{p:?}");
    }
}

#[test]
fn it_is_brought_into_its_range_saved_and_hashed() {
    let made = |swing: Angle| {
        let (rig, sheet) = curtain(2, 2, loose(swing));
        ClothRig3d::new(&rig, 60, vec![sheet]).unwrap()
    };
    let hash = |cloth: &ClothRig3d| -> StateHash {
        let mut h = StateHasher::new();
        cloth.hash_into(&mut h);
        h.finish()
    };
    let half = made(Angle::HALF_TURN);
    assert_eq!(made(Angle::from_degrees(270)), half);
    let cloth = made(Angle::from_degrees(80));
    assert_ne!(hash(&cloth), hash(&half));
    let saved = serde_json::to_string(&cloth).unwrap();
    let loaded: ClothRig3d = serde_json::from_str(&saved).unwrap();
    assert_eq!(loaded, cloth);
    assert_eq!(ClothFeel3d::cloak().swing, Angle::from_degrees(90));
}
