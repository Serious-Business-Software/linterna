//! The touch pad draws its controls where the player's layout puts them, as big and as faint as it says, and a bigger
//! stick needs a longer push (TC-2).

use fixed::{Fx, WorldPos};
use game::touch_controls::{TouchChange, TouchControl, TouchLayout};
use game::{Color, DrawItem, DrawList};
use runtime::input::{DeviceEvent, KeyCode, TouchPad, TouchPhase};

fn drained(pad: &mut TouchPad) -> Vec<DeviceEvent> {
    let mut out = Vec::new();
    pad.drain(&mut out);
    out
}

fn sized(size: u16) -> TouchChange {
    TouchChange {
        size,
        ..TouchChange::default()
    }
}

/// The circles the pad draws: the stick's base, its knob, Action and Start.
fn circles(pad: &TouchPad) -> Vec<(WorldPos, Fx)> {
    let mut list = DrawList::default();
    pad.draw(&mut list);
    let circle = |item: &DrawItem| match item {
        DrawItem::Circle { center, radius, .. } => (*center, *radius),
        other => panic!("{other:?} is not a circle"),
    };
    list.items()
        .iter()
        .map(|(_, _, item)| circle(item))
        .collect()
}

fn circle(x: i32, y: i32, radius: i32) -> (WorldPos, Fx) {
    let at = WorldPos::from_units(Fx::from_int(x), Fx::from_int(y));
    (at, Fx::from_int(radius))
}

#[test]
fn the_controls_are_drawn_where_the_layout_puts_them() {
    let mut pad = TouchPad::new([1280, 720]);
    pad.show();
    let home = [
        circle(180, 560, 80),
        circle(180, 560, 34),
        circle(1160, 600, 60),
        circle(640, 40, 24),
    ];
    assert_eq!(circles(&pad), home);
    let mut layout = TouchLayout::default();
    let change = TouchChange {
        shift: [-60, -100],
        size: 150,
    };
    layout.set_change(TouchControl::Action, change);
    pad.adjust(layout);
    assert_eq!(circles(&pad)[2], circle(1100, 500, 90));
    layout.swapped = true;
    pad.adjust(layout);
    let mirrored = [
        circle(1100, 560, 80),
        circle(1100, 560, 34),
        circle(180, 500, 90),
        circle(640, 40, 24),
    ];
    assert_eq!(circles(&pad), mirrored);
}

#[test]
fn a_bigger_stick_needs_a_longer_push() {
    let mut pad = TouchPad::new([1280, 720]);
    let mut layout = TouchLayout::default();
    layout.set_change(TouchControl::Stick, sized(200));
    pad.adjust(layout);
    pad.contact(1, TouchPhase::Start, [200., 500.]);
    pad.contact(1, TouchPhase::Move, [240., 500.]);
    assert_eq!(drained(&mut pad), []);
    pad.contact(1, TouchPhase::Move, [250., 500.]);
    assert_eq!(drained(&mut pad), [DeviceEvent::Key(KeyCode::KeyD, true)]);
}

#[test]
fn faded_controls_are_drawn_see_through() {
    let mut pad = TouchPad::new([1280, 720]);
    pad.show();
    let mut layout = TouchLayout::default();
    layout.set_opacity(40);
    pad.adjust(layout);
    let mut list = DrawList::default();
    pad.draw(&mut list);
    let alphas = list.items().iter().map(|(_, _, item)| match item {
        DrawItem::Fill { color, .. } => color.a,
        other => panic!("{other:?} is solid"),
    });
    assert_eq!(alphas.collect::<Vec<_>>(), [102; 4]);
    pad.adjust(TouchLayout::default());
    let mut list = DrawList::default();
    pad.draw(&mut list);
    let solid = |item: &DrawItem| match item {
        DrawItem::Circle { color, .. } => matches!(color, Color::Dim | Color::Gray),
        _ => false,
    };
    assert!(list.items().iter().all(|(_, _, item)| solid(item)));
}
