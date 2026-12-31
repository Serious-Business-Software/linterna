//! What a cloth may be made of, and the ranges of its settings (cloth contract, CLO-1 to CLO-6 and CLO-28).

mod cloth_kit;

use cloth_kit::{LINK, bone, curtain, id, ring, row, rows_from, vec};
use fixed::{Angle, Fx, StateHash, Vec3Fx};
use game::StateHasher;
use skel3d::{
    Bone3dId, ClothFeel3d, ClothRig3d, ClothRow3d, ClothSheet3d, Skel3dError, SkeletonData3d,
};

fn cloak() -> ClothFeel3d {
    ClothFeel3d::cloak()
}

fn hash(rig: &ClothRig3d) -> StateHash {
    let mut h = StateHasher::new();
    rig.hash_into(&mut h);
    h.finish()
}

/// The bone and the words of the error.
fn refused(rig: &SkeletonData3d, sheets: Vec<ClothSheet3d>) -> (Bone3dId, &'static str) {
    match ClothRig3d::new(rig, 60, sheets) {
        Err(Skel3dError::BadJoint { bone, problem }) => (bone, problem),
        other => panic!("expected a refusal and got {other:?}"),
    }
}

#[test]
fn a_ribbon_a_curtain_and_a_ring_are_cloth() {
    for rows in [1, 2, 9] {
        let (rig, sheet) = curtain(rows, 4, cloak());
        assert!(ClothRig3d::new(&rig, 60, vec![sheet]).is_ok());
    }
    let (rig, sheet) = ring(3, 16, cloak());
    assert!(ClothRig3d::new(&rig, 60, vec![sheet]).is_ok());
    assert!(ClothRig3d::new(&rig, 60, vec![]).is_ok());
}

#[test]
fn rows_may_have_different_lengths_and_parents() {
    let (rig, mut sheet) = curtain(3, 4, cloak());
    sheet.rows[1].bones.truncate(2);
    // The lower half of the first row's bones hang on its upper half and not on the root.
    sheet.rows[0].bones.drain(..2);
    assert!(ClothRig3d::new(&rig, 60, vec![sheet]).is_ok());
}

#[test]
fn bones_that_are_no_row_are_refused() {
    let (rig, good) = curtain(3, 3, cloak());
    let with = |change: fn(&mut Vec<ClothRow3d>)| {
        let mut sheet = good.clone();
        change(&mut sheet.rows);
        refused(&rig, vec![sheet])
    };
    let missing = with(|rows| rows[1].bones[2] = Bone3dId(900));
    assert_eq!(missing, (Bone3dId(900), "is not in the skeleton"));
    let (bone, problem) = with(|rows| rows[2] = rows[0].clone());
    assert_eq!((bone, problem), (id(0, 0, 3), "is in a cloth twice"));
    let (bone, problem) = with(|rows| rows[1].bones[2] = rows[1].bones[1]);
    assert_eq!((bone, problem), (id(1, 1, 3), "is in a cloth twice"));
    // Upside down, and with a bone left out.
    let (bone, problem) = with(|rows| rows[0].bones.reverse());
    assert_eq!(bone, id(0, 1, 3));
    assert!(problem.contains("child"), "{problem}");
    let (bone, _) = with(|rows| rows[0].bones.retain(|b| *b != id(0, 1, 3)));
    assert_eq!(bone, id(0, 2, 3));
    assert!(with(|rows| rows[1].bones.clear()).1.contains("no bones"));
    assert!(with(|rows| rows.clear()).1.contains("no rows"));
    // The same bone in two sheets.
    let twice = refused(&rig, vec![good.clone(), good.clone()]);
    assert_eq!(twice, (id(0, 0, 3), "is in a cloth twice"));
}

#[test]
fn a_bone_or_an_out_without_a_length_is_refused() {
    let (rig, good) = curtain(2, 2, cloak());
    let mut sheet = good.clone();
    sheet.rows[1].tail = Vec3Fx::ZERO;
    let (at, problem) = refused(&rig, vec![sheet]);
    assert_eq!(at, id(1, 1, 2));
    assert!(problem.contains("length"), "{problem}");

    let mut sheet = good.clone();
    sheet.rows[1].out = Vec3Fx::ZERO;
    let (at, problem) = refused(&rig, vec![sheet]);
    assert_eq!(at, id(1, 0, 2));
    assert!(problem.contains("`out`"), "{problem}");

    // Two bones in one place.
    let mut bones = rig.bones().to_vec();
    bones[3] = bone(Some(Bone3dId(2)), Vec3Fx::ZERO);
    let (at, _) = refused(&SkeletonData3d::new(bones).unwrap(), vec![good]);
    assert_eq!(at, id(0, 0, 2));
}

#[test]
fn a_ring_of_one_or_two_rows_is_refused() {
    for rows in [1, 2] {
        let (rig, mut sheet) = curtain(rows, 2, cloak());
        sheet.closed = true;
        assert!(refused(&rig, vec![sheet]).1.contains("three rows"));
    }
}

#[test]
fn the_caps_hold_to_the_last_one() {
    let (rig, sheet) = curtain(1, 17, cloak());
    assert!(refused(&rig, vec![sheet]).1.contains("16 bones"));
    // 64 rows of 16 points are 1024, and one more row is too many.
    for (rows, good) in [(64, true), (65, false)] {
        let (rig, sheet) = curtain(rows, 15, cloak());
        assert_eq!(ClothRig3d::new(&rig, 60, vec![sheet]).is_ok(), good);
    }
    for (sheets, good) in [(128u16, true), (129, false)] {
        let tops: Vec<Vec3Fx> = (0..i32::from(sheets)).map(|x| vec(x, 0, 0)).collect();
        let strip = |r| ClothSheet3d {
            rows: vec![row(r, 1, Vec3Fx::Z)],
            closed: false,
            feel: cloak(),
        };
        let made = ClothRig3d::new(&rows_from(&tops, 1), 60, (0..sheets).map(strip).collect());
        assert_eq!(made.is_ok(), good);
    }
}

#[test]
fn the_cloak_has_the_values_of_the_contract() {
    let near = |v: Fx, hundredths: i32| assert_eq!(v, Fx::ratio(hundredths, 100));
    let f = cloak();
    near(f.hertz[0], 90);
    near(f.hertz[1], 40);
    near(f.damping, 250);
    near(f.gravity, 500);
    near(f.drag, 80);
    near(f.wind, 100);
    near(f.radius, 10);
    near(f.back[0], 4);
    near(f.back[1], 5);
    near(f.fold, 50);
    near(f.give, 105);
    near(f.shear, 110);
    assert_eq!((f.bend, f.groups), (Angle::from_degrees(25), 0));
}

#[test]
fn settings_are_brought_into_their_ranges() {
    let all = |v: i32, bend: i32| {
        let v = Fx::from_int(v);
        ClothFeel3d {
            hertz: [v; 2],
            damping: v,
            gravity: v,
            drag: v,
            wind: v,
            radius: v,
            groups: 5,
            back: [v; 2],
            bend: Angle::from_degrees(bend),
            swing: Angle::from_degrees(bend),
            fold: v,
            give: v,
            shear: v,
        }
    };
    let whole = Fx::from_int;
    let low = ClothFeel3d {
        gravity: whole(-200),
        give: Fx::ONE,
        shear: Fx::ONE,
        ..all(0, 180)
    };
    let high = ClothFeel3d {
        hertz: [whole(20); 2],
        damping: whole(60),
        gravity: whole(200),
        drag: Fx::ONE,
        wind: whole(10),
        radius: whole(4),
        back: [whole(32); 2],
        fold: Fx::ONE,
        give: whole(4),
        shear: whole(4),
        ..all(0, 180)
    };
    let made = |feel, rate| {
        let (rig, sheet) = curtain(3, 2, feel);
        ClothRig3d::new(&rig, rate, vec![sheet]).unwrap()
    };
    assert_eq!(made(all(-900, 270), 60), made(low, 60));
    assert_eq!(made(all(900, 181), 60), made(high, 60));
    assert_eq!(made(cloak(), 0), made(cloak(), 1));
    assert_eq!(made(cloak(), 9_999), made(cloak(), 1_000));
    assert_ne!(made(cloak(), 60), made(cloak(), 61));
}

#[test]
fn it_is_saved_and_hashed() {
    let (rig, sheet) = ring(5, 3, cloak());
    let made =
        |sheet: &ClothSheet3d, rate| ClothRig3d::new(&rig, rate, vec![sheet.clone()]).unwrap();
    let rig = made(&sheet, 60);
    let saved = serde_json::to_string(&rig).unwrap();
    let loaded: ClothRig3d = serde_json::from_str(&saved).unwrap();
    assert_eq!(loaded, rig);
    assert_eq!(hash(&loaded), hash(&rig));

    let changes: [fn(&mut ClothSheet3d); 14] = [
        |s| s.closed = false,
        |s| s.rows.swap(1, 2),
        |s| s.rows[2].tail = vec(0, -LINK, 1),
        |s| s.rows[2].out = vec(0, 1, 0),
        |s| s.feel.hertz[1] = Fx::ONE,
        |s| s.feel.damping = Fx::ONE,
        |s| s.feel.gravity = Fx::ONE,
        |s| s.feel.drag = Fx::ONE,
        |s| s.feel.wind = Fx::ZERO,
        |s| s.feel.radius = Fx::ONE,
        |s| s.feel.groups = 1,
        |s| s.feel.back[1] = Fx::ONE,
        |s| s.feel.bend = Angle::from_degrees(30),
        |s| s.feel.shear = Fx::from_int(2),
    ];
    let mut seen = vec![hash(&rig), hash(&made(&sheet, 30))];
    for change in changes {
        let mut other = sheet.clone();
        change(&mut other);
        let other = hash(&made(&other, 60));
        assert!(!seen.contains(&other));
        seen.push(other);
    }
}
