//! The settings that come with the engine (cloth contract, CLO-6).

mod cloth_kit;

use cloth_kit::{at, curtain, places, vec};
use fixed::Fx;
use skel3d::{ClothFeel3d, ClothRig3d, ClothState3d, ClothWorld3d};

#[test]
fn a_strip_has_the_values_of_the_contract() {
    let expected = ClothFeel3d {
        hertz: [Fx::from_int(2); 2],
        drag: Fx::ratio(4, 10),
        gravity: Fx::from_int(10),
        ..ClothFeel3d::cloak()
    };
    assert_eq!(ClothFeel3d::strip(), expected);
}

/// How far the hem of a ribbon is behind its pin after a second of gliding at 3 units a second.
fn trails(feel: ClothFeel3d) -> f64 {
    let (rig, sheet) = curtain(1, 4, feel);
    let cloth = ClothRig3d::new(&rig, 60, vec![sheet]).unwrap();
    let mut state = ClothState3d::new();
    let mut most = 0.0_f64;
    for t in 0..60 {
        let root = at(vec(0, 0, 5 * t), 0);
        let mut pose = rig.setup_pose_eval();
        cloth.step(&mut state, root, &mut pose, ClothWorld3d::default());
        most = most.max(places(&state)[4][2].abs());
    }
    most
}

#[test]
fn a_strip_trails_less_than_a_cloak() {
    let [strip, cloak] = [ClothFeel3d::strip(), ClothFeel3d::cloak()].map(trails);
    assert!(
        strip > 0.01 && strip < cloak / 2.0,
        "{strip} next to {cloak}"
    );
}
