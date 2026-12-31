//! Sheets that hang on each other, and bones that are in a cloth and have a spring (cloth contract, CLO-2, CLO-4 and
//! `refuse_springs`).

mod cloth_kit;

use cloth_kit::{LINK, id, row, rows_from, vec};
use fixed::Vec3Fx;
use game::StateHasher;
use skel3d::{
    Bone3dId, BoneData3d, ClothFeel3d, ClothRig3d, ClothRow3d, ClothSheet3d, Skel3dError,
    SkeletonData3d, SpringBone3d, SpringRig3d,
};

/// `rows` rows of two bones, of which each in `hung` hangs on a bone of another.
fn hanging(rows: u16, hung: &[(u16, Bone3dId)]) -> SkeletonData3d {
    let tops: Vec<Vec3Fx> = (0..i32::from(rows)).map(|x| vec(x * 20, 0, 0)).collect();
    let mut bones: Vec<BoneData3d> = rows_from(&tops, 2).bones().to_vec();
    for &(r, on) in hung {
        bones[usize::from(id(r, 0, 2).0)].parent = Some(on);
    }
    let made = SkeletonData3d::new(bones).unwrap();
    // The tests number the bones themselves, so parents have to come first.
    assert!((0..made.bones().len() as u16).all(|b| made.mapped_bone(b) == Some(Bone3dId(b))));
    made
}

fn sheet(rows: &[u16]) -> ClothSheet3d {
    ClothSheet3d {
        rows: rows.iter().map(|&r| row(r, 2, Vec3Fx::Z)).collect(),
        closed: false,
        feel: ClothFeel3d::cloak(),
    }
}

fn problem<T: std::fmt::Debug>(made: Result<T, Skel3dError>) -> (Bone3dId, &'static str) {
    match made {
        Err(Skel3dError::BadJoint { bone, problem }) => (bone, problem),
        other => panic!("expected a refusal and got {other:?}"),
    }
}

#[test]
fn a_sheet_comes_after_those_that_it_hangs_on() {
    // The third row hangs on the second, which hangs on the first.
    let rig = hanging(4, &[(1, id(0, 1, 2)), (2, id(1, 0, 2))]);
    let made = |order: [u16; 4]| {
        let sheets = order.map(|r| sheet(&[r])).to_vec();
        ClothRig3d::new(&rig, 60, sheets).unwrap()
    };
    let right = made([3, 0, 1, 2]);
    assert_eq!(made([3, 2, 1, 0]), right);
    assert_eq!(made([3, 1, 2, 0]), right);
    // Where nothing hangs on anything the order is the one given.
    assert_ne!(made([0, 1, 2, 3]), right);
    let loose = hanging(2, &[]);
    let made = |a, b| ClothRig3d::new(&loose, 60, vec![sheet(&[a]), sheet(&[b])]).unwrap();
    assert_ne!(made(0, 1), made(1, 0));
}

#[test]
fn a_bone_between_two_sheets_does_not_hide_that_one_hangs_on_the_other() {
    let mut bones = hanging(1, &[]).bones().to_vec();
    let end = Bone3dId(bones.len() as u16);
    bones.push(cloth_kit::bone(Some(id(0, 1, 2)), vec(0, -LINK, 0)));
    bones.push(cloth_kit::bone(Some(end), vec(0, -LINK, 0)));
    let rig = SkeletonData3d::new(bones).unwrap();
    let hem = ClothSheet3d {
        rows: vec![ClothRow3d {
            bones: vec![Bone3dId(end.0 + 1)],
            tail: vec(0, -LINK, 0),
            out: Vec3Fx::Z,
        }],
        ..sheet(&[0])
    };
    let made = |sheets| ClothRig3d::new(&rig, 60, sheets).unwrap();
    assert_eq!(
        made(vec![hem.clone(), sheet(&[0])]),
        made(vec![sheet(&[0]), hem])
    );
}

#[test]
fn a_row_on_its_own_sheet_is_refused() {
    let rig = hanging(3, &[(2, id(0, 1, 2))]);
    let (bone, problem) = problem(ClothRig3d::new(&rig, 60, vec![sheet(&[0, 1, 2])]));
    assert_eq!(bone, id(2, 0, 2));
    assert!(problem.contains("its own sheet"), "{problem}");
    // As two sheets it is a cloth.
    assert!(ClothRig3d::new(&rig, 60, vec![sheet(&[2]), sheet(&[0, 1])]).is_ok());
}

#[test]
fn sheets_that_hang_on_each_other_are_refused() {
    // Row 2 hangs on row 0 and row 3 on row 1, and the two sheets have one upper and one lower row each.
    let rig = hanging(4, &[(2, id(0, 1, 2)), (3, id(1, 1, 2))]);
    let ring = vec![sheet(&[0, 3]), sheet(&[1, 2])];
    let (bone, words) = problem(ClothRig3d::new(&rig, 60, ring));
    assert_eq!(bone, id(0, 0, 2));
    assert!(words.contains("through others"), "{words}");

    // The same by way of a third.
    let rig = hanging(6, &[(3, id(0, 1, 2)), (4, id(1, 1, 2)), (5, id(2, 1, 2))]);
    let ring = vec![sheet(&[0, 5]), sheet(&[1, 3]), sheet(&[2, 4])];
    let (_, words) = problem(ClothRig3d::new(&rig, 60, ring));
    assert!(words.contains("through others"), "{words}");
}

#[test]
fn a_bone_in_a_cloth_with_a_spring_is_found() {
    let rig = hanging(2, &[]);
    let cloth = ClothRig3d::new(&rig, 60, vec![sheet(&[0])]).unwrap();
    let springs = |bones: &[Bone3dId]| {
        let made = bones.iter().map(|&bone| SpringBone3d {
            tail: vec(0, -LINK, 0),
            ..SpringBone3d::new(bone)
        });
        SpringRig3d::new(&rig, 60, made).unwrap()
    };
    let beside = springs(&[id(1, 0, 2), id(1, 1, 2)]);
    assert_eq!(cloth.refuse_springs(&beside), Ok(()));
    let on_it = springs(&[id(1, 0, 2), id(0, 1, 2)]);
    let (bone, words) = problem(cloth.refuse_springs(&on_it));
    assert_eq!(bone, id(0, 1, 2));
    assert!(words.contains("spring"), "{words}");
}

#[test]
fn the_order_is_in_the_hash() {
    let rig = hanging(2, &[]);
    let hash = |a, b| {
        let made = ClothRig3d::new(&rig, 60, vec![sheet(&[a]), sheet(&[b])]).unwrap();
        let mut h = StateHasher::new();
        made.hash_into(&mut h);
        h.finish()
    };
    assert_ne!(hash(0, 1), hash(1, 0));
}
