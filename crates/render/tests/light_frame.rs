//! Lights in the draw list: built into a frame's light instances under the world camera, never as shapes or batches.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{Color, DrawItem, DrawList, Space, View};
use render::capture::describe;
use render::draw_list::camera_for_view;
use render::frame::{Frame, LightInstance, build_frame};
use render::present::Camera;

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn light(x: i32, y: i32, radius: i32, color: Color, intensity: u8) -> DrawItem {
    DrawItem::Light {
        center: pos(x, y),
        radius: Fx::from_int(radius),
        color,
        intensity,
    }
}

/// A 16:9 camera on the origin with a half height of 9 units.
fn camera() -> Camera {
    let view = View {
        center: pos(0, 0),
        half_height: Fx::from_int(9),
    };
    camera_for_view(&view, 16.0 / 9.0)
}

fn frame_of(prev: &DrawList, curr: &DrawList, t: f32) -> Frame {
    let mut frame = Frame::default();
    build_frame(prev, curr, t, &camera(), &mut frame);
    frame
}

#[test]
fn a_world_light_becomes_one_light_instance_and_no_shape() {
    let mut list = DrawList::default();
    list.push(1, false, light(3, -2, 4, Color::Yellow, 200));
    list.push(
        2,
        false,
        DrawItem::Rect {
            center: pos(0, 0),
            half: Vec2Fx::new(Fx::ONE, Fx::ONE),
            color: Color::White,
        },
    );
    let frame = frame_of(&list, &list, 1.0);
    assert_eq!(
        frame.lights,
        vec![LightInstance {
            pos: [3.0, -2.0],
            radius: 4.0,
            packed: u32::from(Color::Yellow.palette_index().unwrap()) | 200 << 8,
        }]
    );
    assert_eq!(frame.shapes.len(), 1, "only the rect is a shape");
    assert_eq!(frame.sprites.len(), 0);
    assert_eq!(frame.batches.len(), 1, "a light makes no batch");
}

#[test]
fn a_light_moves_between_ticks_like_any_item() {
    let mut prev = DrawList::default();
    prev.push(1, false, light(0, 0, 2, Color::White, 255));
    let mut curr = DrawList::default();
    curr.push(1, false, light(4, 0, 2, Color::White, 255));
    assert_eq!(frame_of(&prev, &curr, 0.25).lights[0].pos, [1.0, 0.0]);
    let mut snapped = DrawList::default();
    snapped.push(1, true, light(4, 0, 2, Color::White, 255));
    assert_eq!(frame_of(&prev, &snapped, 0.25).lights[0].pos, [4.0, 0.0]);
}

#[test]
fn hidden_lights_are_left_out() {
    let mut list = DrawList::default();
    list.push(1, false, light(0, 0, 3, Color::Clear, 255));
    list.push(2, false, light(0, 0, 3, Color::White, 0));
    list.push(3, false, light(0, 0, 0, Color::White, 255));
    list.push(4, false, light(40, 0, 3, Color::White, 255));
    list.push_in(
        Space::Screen,
        5,
        false,
        light(640, 360, 50, Color::White, 255),
    );
    let frame = frame_of(&list, &list, 1.0);
    assert!(frame.lights.is_empty(), "{:?}", frame.lights);
    assert!(frame.batches.is_empty());
}

#[test]
fn a_light_reaching_into_view_from_outside_is_kept() {
    let mut list = DrawList::default();
    // The view is 16 units wide each side; this light's centre is outside but its radius reaches in.
    list.push(1, false, light(20, 0, 5, Color::Orange, 255));
    assert_eq!(frame_of(&list, &list, 1.0).lights.len(), 1);
}

#[test]
fn a_frame_starts_in_full_daylight() {
    assert_eq!(Frame::default().ambient, 255);
    let mut frame = Frame::default();
    frame.ambient = 10;
    let list = DrawList::default();
    build_frame(&list, &list, 1.0, &camera(), &mut frame);
    assert_eq!(frame.ambient, 255, "building a frame resets it to daylight");
}

#[test]
fn describe_lists_a_light_by_its_reach() {
    let mut list = DrawList::default();
    list.push(7, false, light(3, -2, 4, Color::Yellow, 200));
    assert_eq!(
        describe(&list),
        "1 draw item; id 7: x -1.00..7.00, y -6.00..2.00"
    );
}
