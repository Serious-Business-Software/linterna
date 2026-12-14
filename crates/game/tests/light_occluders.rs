//! Occluder and shadow-casting light items in the draw API (`DrawItem::Occluder`, `DrawItem::LightEx`).

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{Color, DrawItem, DrawList, OccluderShape, Space};

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn vec2(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

#[test]
fn occluder_rect_builds_four_counterclockwise_corners() {
    let shape = OccluderShape::rect(vec2(2, 3));
    assert_eq!(
        shape,
        OccluderShape::Polygon(vec![vec2(-2, -3), vec2(2, -3), vec2(2, 3), vec2(-2, 3),])
    );
}

#[test]
fn draw_list_accepts_occluders_and_shadow_lights_with_id_tracking() {
    let mut list = DrawList::default();
    list.push(
        1,
        false,
        DrawItem::Occluder {
            origin: pos(4, 2),
            shape: OccluderShape::rect(vec2(1, 1)),
        },
    );
    list.push(
        2,
        false,
        DrawItem::Occluder {
            origin: pos(0, 0),
            shape: OccluderShape::Segments(vec![[vec2(0, 0), vec2(5, 0)]]),
        },
    );
    list.push(
        1,
        false,
        DrawItem::LightEx {
            center: pos(0, 0),
            radius: Fx::from_int(6),
            color: Color::Yellow,
            intensity: 200,
            shadows: true,
        },
    );
    // Different DrawItem variants may share an id; repeating the same variant reports a duplicate.
    assert!(list.duplicate_ids().is_empty());

    list.push(
        1,
        false,
        DrawItem::LightEx {
            center: pos(1, 0),
            radius: Fx::from_int(4),
            color: Color::White,
            intensity: 128,
            shadows: false,
        },
    );
    assert_eq!(list.duplicate_ids(), vec![(Space::World, 1)]);
}
