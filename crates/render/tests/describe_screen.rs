//! A capture description marks screen items, whose bounds are in virtual screen pixels.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{Color, DrawItem, DrawList, Space};
use render::capture::describe;

fn rect(x: i32, y: i32) -> DrawItem {
    DrawItem::Rect {
        center: WorldPos::from_units(Fx::from_int(x), Fx::from_int(y)),
        half: Vec2Fx::new(Fx::ONE, Fx::ONE),
        color: Color::Green,
    }
}

#[test]
fn describe_marks_screen_items_and_keeps_world_items_as_before() {
    let mut list = DrawList::default();
    list.push(1, false, rect(2, 0));
    list.push_in(Space::Screen, 1, false, rect(100, 50));
    list.push(1, false, rect(4, 0));
    assert_eq!(
        describe(&list),
        "3 draw items; id 1: x 1.00..5.00, y -1.00..1.00; id 1 (screen): x 99.00..101.00, y 49.00..51.00"
    );
}
