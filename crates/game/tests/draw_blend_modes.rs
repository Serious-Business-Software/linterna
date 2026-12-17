//! Per-item blend modes on a draw list (QW2-2a): plain items keep premultiplied alpha, and an item pushed with
//! `push_blended` reports its mode by index.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{BlendMode, DrawItem, DrawList, FillShape, Rgba, Space};

fn fill() -> DrawItem {
    DrawItem::Fill {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half: Vec2Fx::new(Fx::ONE, Fx::ONE),
        shape: FillShape::Rect,
        color: Rgba::rgb(10, 20, 30),
        layer: 0,
    }
}

#[test]
fn items_blend_with_premultiplied_alpha_unless_pushed_blended() {
    assert_eq!(BlendMode::default(), BlendMode::Alpha);
    let mut list = DrawList::default();
    list.push(1, false, fill());
    list.push_blended(Space::World, 2, false, fill(), BlendMode::Add);
    list.push_in(Space::Screen, 3, true, fill());
    list.push_blended(Space::Screen, 4, true, fill(), BlendMode::Multiply);
    list.push_blended(Space::World, 5, false, fill(), BlendMode::Screen);
    list.push_blended(Space::World, 6, false, fill(), BlendMode::Alpha);
    let modes: Vec<BlendMode> = (0..7).map(|i| list.blend(i)).collect();
    assert_eq!(
        modes,
        [
            BlendMode::Alpha,
            BlendMode::Add,
            BlendMode::Alpha,
            BlendMode::Multiply,
            BlendMode::Screen,
            BlendMode::Alpha,
            BlendMode::Alpha,
        ]
    );
    assert_eq!(list.space(3), Space::Screen);

    let copy = list.clone();
    assert_eq!(copy, list);
    assert_eq!(copy.blend(1), BlendMode::Add);
    let mut plain = DrawList::default();
    for (id, snap, item) in list.items() {
        plain.push(*id, *snap, item.clone());
    }
    assert_ne!(plain, list, "blend modes take part in equality");

    list.clear();
    list.push(1, false, fill());
    assert_eq!(list.blend(0), BlendMode::Alpha, "clear forgets the modes");
}

#[test]
fn a_list_without_blends_prints_as_before() {
    let mut list = DrawList::default();
    list.push(1, false, fill());
    assert!(!format!("{list:?}").contains("blends"));
    list.push_blended(Space::World, 2, false, fill(), BlendMode::Add);
    assert!(format!("{list:?}").contains("blends"));
}
