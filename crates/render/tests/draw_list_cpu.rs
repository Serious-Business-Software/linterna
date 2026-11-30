use fixed::{Fx, Vec2Fx, WorldPos};
use game::{Color, DrawItem, DrawList, View};
use render::draw_list::{build_draw_list, camera_for_view};
use render::instance::SpriteInstance;
use render::sprites::SpriteKind;

fn pos(x: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::ZERO)
}

fn circle(x: i32) -> DrawItem {
    DrawItem::Circle {
        center: pos(x),
        radius: Fx::ONE,
        color: Color::Red,
    }
}

fn rect(x: i32) -> DrawItem {
    DrawItem::Rect {
        center: pos(x),
        half: Vec2Fx::new(Fx::ONE, Fx::ONE),
        color: Color::Red,
    }
}

fn number(value: u32) -> DrawItem {
    DrawItem::Number {
        pos: pos(0),
        value,
        digit_height: Fx::ONE,
        color: Color::White,
    }
}

fn build(prev: &DrawList, curr: &DrawList, t: f32) -> Vec<SpriteInstance> {
    let view = View {
        center: pos(0),
        half_height: Fx::from_int(9),
    };
    let camera = camera_for_view(&view, 16.0 / 9.0);
    let mut out = Vec::new();
    build_draw_list(prev, curr, t, &camera, &mut out);
    out
}

#[test]
fn reordered_lists_still_pair_by_id() {
    let mut prev = DrawList::default();
    prev.push(1, false, circle(0));
    prev.push(2, false, circle(10));
    let mut curr = DrawList::default();
    curr.push(2, false, circle(12));
    curr.push(1, false, circle(2));
    curr.push(3, false, circle(-4));
    let out = build(&prev, &curr, 0.5);
    assert_eq!(out.len(), 3);
    assert_eq!(out[0].pos, [11.0, 0.0]);
    assert_eq!(out[1].pos, [1.0, 0.0]);
    // No previous item with id 3: it draws where it is.
    assert_eq!(out[2].pos, [-4.0, 0.0]);
}

#[test]
fn the_same_id_with_a_different_variant_does_not_interpolate() {
    let mut prev = DrawList::default();
    prev.push(1, false, circle(0));
    let mut curr = DrawList::default();
    curr.push(1, false, rect(4));
    let out = build(&prev, &curr, 0.5);
    assert_eq!(out[0].pos, [4.0, 0.0]);
}

#[test]
fn zero_is_one_digit_and_u32_max_is_ten_centred_digits() {
    let mut list = DrawList::default();
    list.push(1, false, number(0));
    let out = build(&DrawList::default(), &list, 1.0);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].sprite(), SpriteKind::Digit0 as u8);
    assert_eq!(out[0].pos, [0.0, 0.0]);

    let mut list = DrawList::default();
    list.push(1, false, number(u32::MAX));
    let out = build(&DrawList::default(), &list, 1.0);
    assert_eq!(out.len(), 10);
    let digits: Vec<u8> = out
        .iter()
        .map(|i| i.sprite() - SpriteKind::Digit0 as u8)
        .collect();
    assert_eq!(digits, [4, 2, 9, 4, 9, 6, 7, 2, 9, 5]);
    let first = out[0].pos[0];
    let last = out[9].pos[0];
    assert!((first + last).abs() < 1e-4, "{first} {last}");
    assert!((last - first - 9.0 * 0.8).abs() < 1e-4);
}

#[test]
fn a_bad_aspect_falls_back_to_16_by_9() {
    let view = View {
        center: pos(0),
        half_height: Fx::from_int(9),
    };
    let good = camera_for_view(&view, 16.0 / 9.0);
    for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        assert_eq!(camera_for_view(&view, bad), good, "aspect {bad}");
    }
}
