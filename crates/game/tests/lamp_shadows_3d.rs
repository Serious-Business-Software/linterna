//! Whether lamps cast shadows is a setting of the draw list, and off until a game sets it.

use game::d3::{DrawList3d, LampShadows3d, Lighting3d};

#[test]
fn a_list_has_no_lamp_shadows_until_a_game_asks() {
    let mut list = DrawList3d::new();
    assert_eq!(list.lamp_shadows(), None);
    list.set_lamp_shadows(LampShadows3d::default());
    assert_eq!(list.lamp_shadows(), Some(LampShadows3d::new(8)));
    assert!(!list.is_empty());
    assert_ne!(list, DrawList3d::new());
    assert_eq!(list.lighting(), None);
    list.clear();
    assert_eq!(list.lamp_shadows(), None);
    assert!(list.is_empty());
}

#[test]
fn shadows_of_no_lamps_are_the_same_as_not_asking() {
    let mut list = DrawList3d::new();
    list.set_lamp_shadows(LampShadows3d::new(0));
    assert_eq!(list, DrawList3d::new());
    list.set_lamp_shadows(LampShadows3d::new(3));
    assert_eq!(list.lamp_shadows().map(|shadows| shadows.most), Some(3));
    list.set_lamp_shadows(LampShadows3d::new(0));
    assert_eq!(list.lamp_shadows(), None);
    assert!(list.is_empty());
}

#[test]
fn lamp_shadows_leave_the_lighting_as_it_was_set() {
    let mut list = DrawList3d::new();
    list.set_lighting(Lighting3d::default());
    list.set_lamp_shadows(LampShadows3d::new(2));
    assert_eq!(list.lighting(), Some(Lighting3d::default()));
}
