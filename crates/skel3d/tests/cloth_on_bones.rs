//! A cloth hangs on a character that moves, and its bones are turned to its points (cloth contract, CLO-7, CLO-8, CLO-16 and
//! the order in a tick).

mod cloth_kit;

use cloth_kit::{
    LINK, apart, at, bone, curtain, id, places, ring, row, rows_from, saved_points, still, turned,
    units, vec,
};
use fixed::{Affine3, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::Pose3d;
use skel3d::{
    Bone3dId, ClothFeel3d, ClothRig3d, ClothRow3d, ClothSheet3d, ClothState3d, ClothWorld3d,
    Pose3dEval, SkeletonData3d, SpringBone3d, SpringRig3d, SpringState3d,
};

fn cloak() -> ClothFeel3d {
    ClothFeel3d::cloak()
}

fn made(rig: &SkeletonData3d, sheets: &[ClothSheet3d]) -> ClothRig3d {
    ClothRig3d::new(rig, 60, sheets.to_vec()).unwrap()
}

fn step(cloth: &ClothRig3d, state: &mut ClothState3d, root: Pose3d, pose: &mut Pose3dEval) {
    cloth.step(state, root, pose, ClothWorld3d::default());
}

/// Where the bone ends in the pose, in the space of the character.
fn end(pose: &Pose3dEval, bone: Bone3dId, tail: Vec3Fx) -> [f64; 3] {
    units(pose.world_pos(bone).add(pose.world_rot(bone).rotate(tail)))
}

/// Where the character that glides, stops and turns is.
fn walk(t: i32) -> Pose3d {
    at(
        vec(2 * t.min(60), 0, 3 * t.min(60)),
        (t - 80).clamp(0, 40) * 4,
    )
}

#[test]
fn without_drag_it_goes_along_as_if_the_character_stood() {
    let feel = ClothFeel3d {
        drag: Fx::ZERO,
        ..cloak()
    };
    let (rig, sheet) = ring(6, 3, feel);
    let cloth = made(&rig, &[sheet]);
    let mut states = [ClothState3d::new(), ClothState3d::new()];
    for t in 0..160 {
        let mut poses = [rig.setup_pose_eval(), rig.setup_pose_eval()];
        poses[0].local[0].rot = turned(Vec3Fx::X, t % 30);
        poses[1].local[0].rot = turned(Vec3Fx::X, t % 30);
        step(&cloth, &mut states[0], walk(t), &mut poses[0]);
        step(&cloth, &mut states[1], still(), &mut poses[1]);
        for (a, b) in places(&states[0]).iter().zip(places(&states[1])) {
            assert!(apart(*a, b) < 2e-4, "{t}: {a:?} {b:?}");
        }
    }
}

#[test]
fn with_drag_the_hem_stays_where_it_was_in_the_world() {
    let hem = |drag: Fx, to: Pose3d| {
        let feel = ClothFeel3d {
            drag,
            gravity: Fx::ZERO,
            hertz: [Fx::ZERO; 2],
            ..cloak()
        };
        let (rig, sheet) = ring(5, 3, feel);
        let cloth = made(&rig, &[sheet]);
        let mut state = ClothState3d::new();
        let mut pose = rig.setup_pose_eval();
        step(&cloth, &mut state, still(), &mut pose);
        // The hem of the first row, seen from the world, before and after the character went to `to` in one tick.
        let place = |root: Pose3d, pose: &Pose3dEval| {
            let last = id(0, 2, 3);
            let down = pose.world_rot(last).rotate(vec(0, -LINK, 0));
            let at = root.rot.rotate(pose.world_pos(last).add(down));
            units(WorldPos3::ORIGIN.delta_to(root.pos.offset(at)))
        };
        let before = place(still(), &pose);
        let mut pose = rig.setup_pose_eval();
        step(&cloth, &mut state, to, &mut pose);
        apart(before, place(to, &pose))
    };
    let aside = at(vec(10, 0, 0), 0);
    let [none, half, all] = [Fx::ZERO, Fx::ratio(1, 2), Fx::ONE].map(|d| hem(d, aside));
    assert!((none - 0.1).abs() < 1e-3, "{none}");
    assert!((half - 0.05).abs() < 0.01, "{half}");
    // The pin went, and a row that keeps its length lifts its hem for that.
    assert!(all < 0.02, "{all}");
    // A turn about the character's own axis, half a unit from which the row hangs.
    let round = at(Vec3Fx::ZERO, 10);
    let [none, all] = [Fx::ZERO, Fx::ONE].map(|d| hem(d, round));
    assert!((none - 0.087).abs() < 2e-3, "{none}");
    assert!(all < 0.02, "{all}");
}

#[test]
fn it_trails_a_glide_swings_past_a_stop_and_comes_to_rest() {
    let feel = ClothFeel3d {
        gravity: Fx::from_int(5),
        radius: Fx::ratio(1, 10),
        ..cloak()
    };
    let (rig, sheet) = curtain(5, 4, feel);
    let cloth = made(&rig, &[sheet]);
    let mut state = ClothState3d::new();
    let hem = |state: &ClothState3d| places(state)[4];
    let mut lean = Vec::new();
    for t in 0..900 {
        // It glides along Z for a second and stops.
        let root = at(vec(0, 0, 3 * t.min(60)), 0);
        step(&cloth, &mut state, root, &mut rig.setup_pose_eval());
        lean.push(hem(&state)[2]);
    }
    assert!(lean[59] < -0.1, "{}", lean[59]);
    let past = lean[60..].iter().fold(0.0, |a: f64, b| a.max(*b));
    assert!(past > 0.02, "{past}");
    // It may stop a little before it hangs straight (CLO-23).
    assert!(lean[899].abs() < 0.046, "{}", lean[899]);
}

#[test]
fn the_bones_end_near_their_points_and_keep_their_lengths() {
    let (rig, sheet) = ring(9, 4, cloak());
    let cloth = made(&rig, &[sheet]);
    let mut state = ClothState3d::new();
    for t in 0..200_i32 {
        let mut pose = rig.setup_pose_eval();
        pose.local[0].rot = turned(vec(1, 0, 2), (t % 40 - 20).abs());
        let given = pose.clone();
        step(&cloth, &mut state, walk(t), &mut pose);
        for (after, before) in pose.local.iter().zip(&given.local) {
            assert_eq!((after.pos, after.scale), (before.pos, before.scale));
        }
        assert_eq!(pose.local[..2], given.local[..2]);
        let points = places(&state);
        for r in 0..9 {
            let first = usize::from(r) * 5;
            assert!(apart(points[first], units(pose.world_pos(id(r, 0, 4)))) < 1e-4);
            for k in 0..4 {
                let there = end(&pose, id(r, k, 4), vec(0, -LINK, 0));
                let off = apart(points[first + usize::from(k) + 1], there);
                assert!(off < 0.05, "{t}: {off}");
            }
        }
    }
}

#[test]
fn a_bone_gets_no_twist() {
    let feel = ClothFeel3d {
        hertz: [Fx::ONE; 2],
        ..cloak()
    };
    let (rig, sheet) = curtain(3, 3, feel);
    let cloth = made(&rig, &[sheet]);
    let mut state = ClothState3d::new();
    step(&cloth, &mut state, still(), &mut rig.setup_pose_eval());
    let mut leaned = 0;
    for t in 0..60 {
        let mut pose = rig.setup_pose_eval();
        pose.local[0].rot = turned(Vec3Fx::Z, t);
        let over = pose.world_rot(id(1, 0, 3));
        step(&cloth, &mut state, still(), &mut pose);
        // The first bone of a row: what it is turned by is no more than the angle between the two ways it points.
        let now = pose.world_rot(id(1, 0, 3));
        let ways = [over, now].map(|q| units(q.rotate(vec(0, -100, 0))));
        let cos: f64 = (0..3).map(|i| ways[0][i] * ways[1][i]).sum();
        let angle = f64::from(over.angle_between(now).0) / f64::from(u32::MAX) * 360.0;
        let least = cos.clamp(-1.0, 1.0).acos().to_degrees();
        assert!((angle - least).abs() < 0.5, "{t}: {angle} {least}");
        leaned += i32::from(angle > 5.0);
    }
    assert!(leaned > 20);
}

#[test]
fn a_bone_that_ends_where_it_starts_keeps_its_rotation() {
    let (rig, sheet) = curtain(2, 3, cloak());
    let cloth = made(&rig, &[sheet]);
    let mut state = ClothState3d::new();
    let mut pose = rig.setup_pose_eval();
    // A clip can bring the second bone to the start of the first.
    pose.local[usize::from(id(0, 1, 3).0)].pos = Vec3Fx::ZERO;
    let own = turned(vec(1, 2, 3), 77);
    pose.local[usize::from(id(0, 0, 3).0)].rot = own;
    step(&cloth, &mut state, still(), &mut pose);
    assert_eq!(pose.local[usize::from(id(0, 0, 3).0)].rot, own);
}

/// A curtain of three rows of three bones, and below the middle one a row of two bones on its end.
fn with_a_strip(feel: ClothFeel3d) -> (SkeletonData3d, [ClothSheet3d; 2]) {
    let (rig, sheet) = curtain(3, 3, feel);
    let mut bones = rig.bones().to_vec();
    let first = bones.len() as u16;
    bones.push(bone(Some(id(1, 2, 3)), vec(0, -LINK, 0)));
    bones.push(bone(Some(Bone3dId(first)), vec(0, -LINK, 0)));
    let strip = ClothSheet3d {
        rows: vec![ClothRow3d {
            bones: vec![Bone3dId(first), Bone3dId(first + 1)],
            tail: vec(0, -LINK, 0),
            out: Vec3Fx::Z,
        }],
        closed: false,
        feel,
    };
    (SkeletonData3d::new(bones).unwrap(), [sheet, strip])
}

#[test]
fn a_strip_hangs_on_the_sheet_of_this_tick() {
    let (rig, [sheet, strip]) = with_a_strip(cloak());
    let cloth = made(&rig, &[strip, sheet]);
    let mut state = ClothState3d::new();
    let mut swung = 0.0;
    for t in 0..150 {
        let mut pose = rig.setup_pose_eval();
        step(&cloth, &mut state, walk(t), &mut pose);
        let points = places(&state);
        let over = end(&pose, id(1, 2, 3), vec(0, -LINK, 0));
        assert!(apart(points[12], over) < 1e-4, "{t}");
        // It lags behind what it hangs on by itself: its bones do not just go on straight.
        let bent = pose.local[11].rot.angle_between(QuatFx::IDENTITY);
        swung = f64::max(swung, f64::from(bent.0) / f64::from(u32::MAX) * 360.0);
    }
    assert!(swung > 5.0, "{swung}");
}

#[test]
fn a_spring_below_a_cloth_is_carried_and_keeps_its_own_turn() {
    let (rig, [sheet, strip]) = with_a_strip(cloak());
    let cloth = made(&rig, &[sheet]);
    let tassel = strip.rows[0].bones.clone();
    let spring = |&bone: &Bone3dId| SpringBone3d {
        tail: vec(0, -LINK, 0),
        drag: Fx::ONE,
        ..SpringBone3d::new(bone)
    };
    let springs = SpringRig3d::new(&rig, 60, tassel.iter().map(spring)).unwrap();
    cloth.refuse_springs(&springs).unwrap();
    let (mut state, mut swing) = (ClothState3d::new(), SpringState3d::new());
    let mut carried = 0.0;
    for t in 0..100 {
        let mut pose = rig.setup_pose_eval();
        springs.step(&mut swing, walk(t), &mut pose);
        let before = pose.clone();
        step(&cloth, &mut state, walk(t), &mut pose);
        for b in &tassel {
            let b = usize::from(b.0);
            assert_eq!(pose.local[b], before.local[b]);
        }
        let went = apart(
            units(pose.world_pos(tassel[1])),
            units(before.world_pos(tassel[1])),
        );
        carried = f64::max(carried, went);
    }
    assert!(carried > 0.05, "{carried}");
}

#[test]
fn a_model_that_was_made_lying_down_and_half_as_large_moves_the_same() {
    let root = Affine3::from_trs(
        vec(20, 10, -30),
        turned(Vec3Fx::X, 90),
        Vec3Fx::splat(Fx::ratio(1, 2)),
    );
    let into = root.inverse().unwrap();
    let feel = ClothFeel3d {
        back: [Fx::from_int(9); 2],
        ..cloak()
    };
    // The same curtain, once as it is and once seen from the lying model.
    let (stands, sheet) = curtain(3, 3, feel);
    let mut bones = stands.bones().to_vec();
    let lying = QuatFx::look_rotation(into.cols[2].neg(), into.cols[1]);
    bones[0].rest_pos = into.translation;
    bones[0].rest_rot = lying;
    bones[0].rest_scale = Vec3Fx::splat(Fx::from_int(2));
    let lies = SkeletonData3d::new(bones)
        .unwrap()
        .with_root_transform(root);
    let cloths = [
        made(&stands, std::slice::from_ref(&sheet)),
        made(&lies, &[sheet]),
    ];
    let mut states = [ClothState3d::new(), ClothState3d::new()];
    for t in 0..150 {
        let mut poses = [stands.setup_pose_eval(), lies.setup_pose_eval()];
        for i in 0..2 {
            step(&cloths[i], &mut states[i], walk(t), &mut poses[i]);
        }
        let last = id(2, 2, 3);
        let one = units(poses[0].world_pos(last));
        let other = units(root.apply(poses[1].world_pos(last)));
        assert!(apart(one, other) < 0.004, "{t}: {one:?} {other:?}");
    }
    assert_eq!(saved_points(&states[1]).len(), 12);
}

#[test]
fn two_sheets_feel_the_root_each_in_its_own_way() {
    let tops = [vec(0, 100, 0), vec(100, 100, 0)];
    let rig = rows_from(&tops, 3);
    let strip = |r: u16, drag: Fx| ClothSheet3d {
        rows: vec![row(r, 3, Vec3Fx::Z)],
        closed: false,
        feel: ClothFeel3d { drag, ..cloak() },
    };
    let cloth = made(&rig, &[strip(0, Fx::ZERO), strip(1, Fx::ONE)]);
    let mut state = ClothState3d::new();
    let mut behind = [0.0_f64; 2];
    for t in 0..30 {
        let root = at(vec(0, 0, 3 * t), 0);
        step(&cloth, &mut state, root, &mut rig.setup_pose_eval());
        let points = places(&state);
        behind = [behind[0].min(points[3][2]), behind[1].min(points[7][2])];
    }
    assert!(behind[0] > -1e-3 && behind[1] < -0.1, "{behind:?}");
}
