//! Skeletal animation contract test 4 (rule 6): the chain fixture's setup world transforms for each inherit mode
//! under rotated, non-uniformly scaled, sheared and reflected parents, against values worked by hand from rule 6.

use fixed::{Affine, Fx, Sat};
use skel::conformance::chain;

fn m(a: i32, b: i32, c: i32, d: i32, tx: i32, ty: i32) -> Affine {
    let f = Fx::from_int;
    Affine {
        a: f(a),
        b: f(b),
        c: f(c),
        d: f(d),
        tx: f(tx),
        ty: f(ty),
    }
}

#[test]
fn setup_pose_world_transforms() {
    let data = chain();
    let (world, sat) = data.setup_world();
    assert_eq!(sat, Sat(0));
    let at = |name: &str| world[data.bone(name).expect("bone").index()];
    assert_eq!(at("root"), Affine::IDENTITY);
    // torso: P = [[0, 3], [2, 0]] at (5, 7), det -6. Each child: L = [[0, -1], [1, 0]] at l = (1, 0).
    assert_eq!(at("torso"), m(0, 3, 2, 0, 5, 7));
    assert_eq!(at("torso_normal"), m(3, 0, 0, -2, 5, 9), "P*L");
    assert_eq!(at("torso_only_translation"), m(0, -1, 1, 0, 5, 9), "L");
    assert_eq!(
        at("torso_no_rotation"),
        m(0, -2, 3, 0, 5, 9),
        "diag(2, 6/2) * L"
    );
    assert_eq!(
        at("torso_no_scale"),
        m(1, 0, 0, -1, 5, 9),
        "[[0, 1], [1, 0]] * L: a quarter turn, reflected"
    );
    // lean: P = [[-2, 0], [0, 1]] at (-5, 0), det -2.
    assert_eq!(at("lean"), m(-2, 0, 0, 1, -5, 0));
    assert_eq!(at("lean_normal"), m(0, 2, 1, 0, -7, 0), "P*L");
    assert_eq!(at("lean_only_translation"), m(0, -1, 1, 0, -7, 0), "L");
    assert_eq!(
        at("lean_no_rotation"),
        m(0, -2, 1, 0, -7, 0),
        "diag(2, 2/2) * L"
    );
    assert_eq!(
        at("lean_no_scale"),
        m(0, 1, 1, 0, -7, 0),
        "[[-1, 0], [0, 1]] * L: half a turn, reflected"
    );
}

#[test]
fn ids_name_their_items() {
    let data = chain();
    let torso = data.bone("torso").expect("torso");
    assert_eq!(torso.index(), 1);
    assert!(torso.belongs_to(&data));
    assert_eq!(data.bone("nobody"), None);
    assert_eq!(data.animation("walk"), None);
    let mut other = chain();
    other.fingerprint = 7;
    assert!(!torso.belongs_to(&other));
    assert_eq!(other.bone("torso").map(|b| b.tag()), Some(7));
}

#[test]
fn saturation_is_counted() {
    let mut data = chain();
    data.bones[1].setup.scale_x = Fx::from_int(30_000);
    data.bones[1].setup.scale_y = Fx::from_int(30_000);
    data.bones[2].setup.scale_x = Fx::from_int(30_000);
    let (_, sat) = data.setup_world();
    assert!(sat.0 > 0);
}
