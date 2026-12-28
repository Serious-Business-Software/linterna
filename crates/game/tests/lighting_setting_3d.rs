//! The lighting of a 3D scene is a setting of the draw list, and off until a game sets it.

use fixed::Fx;
use game::d3::{DrawList3d, Lighting3d};

#[test]
fn a_list_has_no_lighting_until_a_game_sets_it() {
    let mut list = DrawList3d::new();
    assert_eq!(list.lighting(), None);
    assert!(list.is_empty());
    list.set_lighting(Lighting3d::default());
    assert_eq!(list.lighting(), Some(Lighting3d::default()));
    assert!(!list.is_empty());
    assert_ne!(list, DrawList3d::new());
    list.clear();
    assert_eq!(list.lighting(), None);
    assert!(list.is_empty());
}

#[test]
fn near_light_is_whole_by_default_and_can_be_left_out() {
    let whole = Lighting3d::default();
    assert_eq!([whole.contact, whole.bounce, whole.reach], [Fx::ONE; 3]);
    let lights = Lighting3d::LIGHTS_ONLY;
    assert_eq!([lights.contact, lights.bounce, lights.reach], [Fx::ZERO; 3]);
}
