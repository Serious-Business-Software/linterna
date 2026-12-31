//! Wind on a cloth, and how far behind the animation it gets (cloth contract, CLO-13 and CLO-15).

mod cloth_kit;

use cloth_kit::{LINK, at, curtain, id, places, row, rows_from, still, turned, units, vec};
use fixed::{Fx, QuatFx, Vec3Fx};
use skel3d::{
    Bone3dId, ClothFeel3d, ClothRig3d, ClothRow3d, ClothSheet3d, ClothState3d, ClothWorld3d,
    Pose3dEval, SkeletonData3d, Wind3d,
};

fn blowing<'a>(push: Vec3Fx) -> ClothWorld3d<'a> {
    ClothWorld3d {
        wind: Wind3d::steady(push),
        ..ClothWorld3d::default()
    }
}

fn hem(state: &ClothState3d) -> Vec<f64> {
    places(state)
        .iter()
        .skip(1)
        .step_by(2)
        .map(|p| p[2])
        .collect()
}

/// Three ribbons of one bone beside each other, which are not tied.
fn ribbons(feel: ClothFeel3d) -> (SkeletonData3d, Vec<ClothSheet3d>) {
    let tops = [vec(0, 100, 0), vec(50, 100, 0), vec(100, 100, 0)];
    let rig = rows_from(&tops, 1);
    let sheet = |r: u16| ClothSheet3d {
        rows: vec![row(r, 1, Vec3Fx::Z)],
        closed: false,
        feel,
    };
    (rig, (0..3).map(sheet).collect())
}

#[test]
fn a_wind_blows_as_hard_as_a_gravity_of_the_same_strength() {
    // One rig falls to the side by gravity as its root lies on its back, the other one is blown there.
    let feel = ClothFeel3d {
        gravity: Fx::ZERO,
        wind: Fx::ratio(3, 2),
        ..ClothFeel3d::cloak()
    };
    let heavy = ClothFeel3d {
        gravity: Fx::from_int(6),
        ..feel
    };
    let (rig, sheet) = curtain(3, 3, feel);
    let blown = ClothRig3d::new(&rig, 60, vec![sheet.clone()]).unwrap();
    let falls = ClothSheet3d {
        feel: heavy,
        ..sheet
    };
    let falls = ClothRig3d::new(&rig, 60, vec![falls]).unwrap();
    let mut lying = still();
    lying.rot = turned(Vec3Fx::X, 90);
    let (mut one, mut other) = (ClothState3d::new(), ClothState3d::new());
    for _ in 0..200 {
        let mut pose = rig.setup_pose_eval();
        blown.step(&mut one, still(), &mut pose, blowing(vec(0, 0, 400)));
        let mut pose = rig.setup_pose_eval();
        falls.step(&mut other, lying, &mut pose, ClothWorld3d::default());
    }
    for (a, b) in places(&one).iter().zip(places(&other)) {
        assert!(cloth_kit::apart(*a, b) < 1e-3, "{a:?} {b:?}");
    }
    assert!(places(&one)[3][2] > 0.1);
}

#[test]
fn the_wind_is_that_of_the_world() {
    let (rig, sheets) = ribbons(ClothFeel3d::cloak());
    let cloth = ClothRig3d::new(&rig, 60, sheets).unwrap();
    let blown = |degrees: i32| {
        let mut state = ClothState3d::new();
        for _ in 0..300 {
            let mut pose = rig.setup_pose_eval();
            cloth.step(
                &mut state,
                at(Vec3Fx::ZERO, degrees),
                &mut pose,
                blowing(vec(0, 0, 400)),
            );
        }
        let [x, _, z] = places(&state)[1];
        [x, z]
    };
    assert!(blown(0)[1] > 0.05);
    // Seen from a character that faces the other way, the wind comes from its front, and from its side after a quarter.
    assert!(blown(180)[1] < -0.05);
    assert!(blown(90)[0].abs() > 0.05 && blown(90)[1].abs() < 0.01);
}

#[test]
fn a_gust_comes_later_on_each_bone_and_goes_by_the_tick() {
    let feel = ClothFeel3d {
        gravity: Fx::ZERO,
        ..ClothFeel3d::cloak()
    };
    let (rig, sheets) = ribbons(feel);
    let run = |from: u64, gust: Fx| {
        let cloth = ClothRig3d::new(&rig, 60, sheets.clone()).unwrap();
        let mut state = ClothState3d::new();
        let mut hems = Vec::new();
        for t in 0..300 {
            let world = ClothWorld3d {
                wind: Wind3d::steady(vec(0, 0, 500)).gusting(gust, from + t),
                ..ClothWorld3d::default()
            };
            cloth.step(&mut state, still(), &mut rig.setup_pose_eval(), world);
            hems.push(hem(&state));
        }
        hems
    };
    let gusts = run(0, Fx::ONE);
    assert_eq!(gusts, run(0, Fx::ONE));
    assert_ne!(gusts, run(40, Fx::ONE));
    // The ribbons do not swing together, and in an even wind they do.
    let spread = |hems: &[Vec<f64>]| {
        let last = hems
            .iter()
            .map(|h| (h[0] - h[1]).abs() + (h[1] - h[2]).abs());
        last.fold(0.0, f64::max)
    };
    assert!(spread(&gusts) > 0.01, "{}", spread(&gusts));
    assert!(spread(&run(0, Fx::ZERO)) < 1e-9);
}

#[test]
fn a_pin_feels_no_wind() {
    let (rig, sheet) = curtain(3, 2, ClothFeel3d::cloak());
    let cloth = ClothRig3d::new(&rig, 60, vec![sheet]).unwrap();
    let mut state = ClothState3d::new();
    let mut pose = rig.setup_pose_eval();
    cloth.step(
        &mut state,
        still(),
        &mut pose,
        blowing(vec(9_000, 0, 9_000)),
    );
    for p in cloth_kit::saved_points(&state).iter().step_by(3) {
        assert_eq!(p[3..], [0; 3]);
    }
}

/// A row of three bones whose rest rotations all differ, though it hangs straight down, and `out` toward plus Z.
fn twisted(feel: ClothFeel3d) -> (SkeletonData3d, ClothSheet3d) {
    let plain = rows_from(&[vec(0, 100, 0)], 3);
    let mut bones = plain.bones().to_vec();
    let turns = [
        turned(Vec3Fx::Y, 90),
        turned(vec(1, 2, 3), 130),
        turned(Vec3Fx::Z, 180),
    ];
    let mut over = QuatFx::IDENTITY;
    let mut own = Vec3Fx::ZERO;
    for (k, turn) in turns.into_iter().enumerate() {
        let b = usize::from(id(0, k as u16, 3).0);
        if k > 0 {
            bones[b].rest_pos = over.conjugate().rotate(vec(0, -LINK, 0));
        }
        bones[b].rest_rot = over.conjugate().mul(turn);
        over = turn;
        own = over.conjugate().rotate(vec(0, -LINK, 0));
    }
    let sheet = ClothSheet3d {
        rows: vec![ClothRow3d {
            bones: (0..3).map(|k| id(0, k, 3)).collect(),
            tail: own,
            out: turns[0].conjugate().rotate(Vec3Fx::Z),
        }],
        closed: false,
        feel,
    };
    (SkeletonData3d::new(bones).unwrap(), sheet)
}

/// How far each free point is in front of where the pose has it, along `out`.
fn before(state: &ClothState3d, pose: &Pose3dEval, sheet: &ClothSheet3d, out: Vec3Fx) -> Vec<f64> {
    let bones = &sheet.rows[0].bones;
    let mut goals: Vec<Vec3Fx> = bones[1..].iter().map(|&b| pose.world_pos(b)).collect();
    let last: Bone3dId = bones[bones.len() - 1];
    let tail = pose.world_rot(last).rotate(sheet.rows[0].tail);
    goals.push(pose.world_pos(last).add(tail));
    let out = units(out);
    let front = |(at, goal): (&[f64; 3], &Vec3Fx)| {
        let goal = units(*goal);
        (0..3).map(|i| (at[i] - goal[i]) * out[i]).sum()
    };
    places(state)[1..].iter().zip(&goals).map(front).collect()
}

#[test]
fn it_gets_no_further_behind_the_animation_than_back() {
    let feel = ClothFeel3d {
        back: [Fx::ratio(1, 20), Fx::ratio(1, 50)],
        bend: fixed::Angle::HALF_TURN,
        ..ClothFeel3d::cloak()
    };
    let (rig, sheet) = twisted(feel);
    let cloth = ClothRig3d::new(&rig, 60, vec![sheet.clone()]).unwrap();
    let least = [0.07, 0.09, 0.11];
    // The hips turn, and the bound turns with them.
    for degrees in [0, 70, 180] {
        let hips = turned(Vec3Fx::Y, degrees);
        let out = hips.rotate(Vec3Fx::Z);
        let mut state = ClothState3d::new();
        let mut deepest = [0.0_f64; 3];
        for t in 0..400 {
            let mut pose = rig.setup_pose_eval();
            pose.local[0].rot = hips;
            let given = pose.clone();
            // It comes from the front, and later from the back.
            let push = out.scale(Fx::from_int(if t < 200 { -40 } else { 40 }));
            cloth.step(&mut state, still(), &mut pose, blowing(push));
            let front = before(&state, &given, &sheet, out);
            if t < 200 {
                for k in 0..3 {
                    deepest[k] = deepest[k].min(front[k]);
                }
            } else if t == 399 {
                assert!(front[2] > 0.3, "nothing holds it in front: {front:?}");
            }
        }
        for k in 0..3 {
            let off = deepest[k] + least[k];
            assert!(off.abs() < 1e-3, "{degrees}, {k}: {}", deepest[k]);
        }
    }
}

#[test]
fn the_bound_follows_the_animated_bone_and_not_the_solved_one() {
    // The animation swings the row out to the side. `out` of its bones swings with it, whatever the wind does to the cloth.
    let feel = ClothFeel3d {
        back: [Fx::ZERO, Fx::ZERO],
        gravity: Fx::ZERO,
        ..ClothFeel3d::cloak()
    };
    let (rig, sheet) = curtain(1, 3, feel);
    let cloth = ClothRig3d::new(&rig, 60, vec![sheet.clone()]).unwrap();
    let mut state = ClothState3d::new();
    let lift = turned(Vec3Fx::X, 40);
    let out = lift.rotate(Vec3Fx::Z);
    for _ in 0..200 {
        let mut pose = rig.setup_pose_eval();
        pose.local[usize::from(id(0, 0, 3).0)].rot = lift;
        let given = pose.clone();
        let push = out.scale(Fx::from_int(-30)).add(vec(1_000, 0, 0));
        cloth.step(&mut state, still(), &mut pose, blowing(push));
        for front in before(&state, &given, &sheet, out) {
            assert!(front > -1e-3, "{front}");
        }
    }
    // It did swing to the side, so its bones point elsewhere than the animation's.
    assert!(places(&state)[3][0] > 0.2);
}
