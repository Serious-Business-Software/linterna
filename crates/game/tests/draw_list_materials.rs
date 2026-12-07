use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::render::{MaterialId, MaterialUse, TargetId};
use game::{Color, DrawItem, DrawList, Rgba, SourceRect, Space};

const FLASH: MaterialId = MaterialId::new("flash");

fn at(x: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::ZERO)
}

fn minimap() -> DrawItem {
    DrawItem::Target {
        center: at(3),
        half: Vec2Fx::new(Fx::from_int(2), Fx::from_int(2)),
        target: TargetId(1),
        source: Some(SourceRect::new(0, 0, 96, 96)),
        angle: Angle(0),
        flip_x: false,
        flip_y: true,
        tint: Rgba::rgb(255, 255, 255),
        layer: 4,
    }
}

fn dot(x: i32) -> DrawItem {
    DrawItem::Circle {
        center: at(x),
        radius: Fx::ONE,
        color: Color::Red,
    }
}

#[test]
fn materials_follow_their_items() {
    let mut list = DrawList::default();
    let flash = MaterialUse::new(FLASH, [Fx::ONE, Fx::ZERO, Fx::ZERO, Fx::ZERO]);
    let dim = MaterialUse::new(MaterialId::new("dim"), [Fx(5); 4]);
    list.push(1, false, dot(0));
    list.push_material(Space::World, 2, false, dot(1), flash);
    list.push_in(Space::Screen, 3, true, minimap());
    list.push_material(Space::Screen, 4, true, minimap(), dim);
    assert_eq!(list.items().len(), 4);
    assert_eq!(list.material(0), None);
    assert_eq!(list.material(1), Some(flash));
    assert_eq!(list.material(2), None);
    assert_eq!(list.material(3), Some(dim));
    assert_eq!(list.material(4), None);
    assert_eq!(list.space(3), Space::Screen);
    assert_eq!(list.items()[3], (4, true, minimap()));
}

#[test]
fn clear_forgets_materials() {
    let mut list = DrawList::default();
    let flash = MaterialUse::new(FLASH, [Fx::ZERO; 4]);
    list.push_material(Space::World, 1, false, dot(0), flash);
    list.clear();
    list.push(1, false, dot(0));
    assert_eq!(list.material(0), None);
    let mut plain = DrawList::default();
    plain.push(1, false, dot(0));
    assert_eq!(list, plain);
}

#[test]
fn lists_differing_only_in_materials_are_not_equal() {
    let (mut a, mut b) = (DrawList::default(), DrawList::default());
    a.push(1, false, dot(0));
    b.push_material(
        Space::World,
        1,
        false,
        dot(0),
        MaterialUse::new(FLASH, [Fx::ZERO; 4]),
    );
    assert_ne!(a, b);
    assert_eq!(a.items(), b.items());
}
