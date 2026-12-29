//! The list of colliders for tools has the ground itself, not a box around it.

mod on_ground;

use field3d::{FieldEdit3, Shape3};
use fixed::QuatFx;
use on_ground::*;

#[test]
fn it_is_the_ground_as_it_is_now() {
    let mut w = world();
    let soil = w.add_field(flat(), mm(600)).unwrap();
    drop(&mut w, cube(500), at(0, 500, 0), QuatFx::IDENTITY);
    let mut list = game::d3::SpatialWorld3d::new();
    w.describe_spatial(&mut list);
    assert_eq!((list.bodies.len(), list.fields.len()), (1, 1));
    assert_eq!(Some(&list.fields[0].1), w.field(soil));

    let hole = FieldEdit3::carve(Shape3::ball(m(1)));
    w.edit_field(soil, &hole).unwrap();
    assert_ne!(Some(&list.fields[0].1), w.field(soil));
    list.clear();
    assert!(list.is_empty());
    w.describe_spatial(&mut list);
    assert_eq!(Some(&list.fields[0].1), w.field(soil));
}
