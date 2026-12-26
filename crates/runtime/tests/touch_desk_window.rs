//! Resize and fold contract: on a closed iPhone Duo a landscape game's stick is held where it is drawn, below the frame,
//! and the adjusting screen has it in the same place.

use game::platform::TouchMode;
use game::touch_controls::TouchControl;
use game::{DrawItem, DrawList, FillShape, Screen, ScreenSetup, WorldPos};
use runtime::input::{DeviceEvent, KeyCode, TouchDesk, TouchPhase};

const SIZE: [u32; 2] = [1398, 2034];

#[test]
fn the_pad_the_drawing_and_the_adjusting_screen_agree() {
    let setup = ScreenSetup {
        screen: Screen::LANDSCAPE,
        insets: [0, 0, 252, 102],
        phone: true,
    };
    let mut desk = TouchDesk::new(TouchMode::Controls, true, None);
    desk.set_viewport(SIZE);
    desk.set_screen(setup);
    let spot = |desk: &TouchDesk, control| {
        let controls = desk.controls().expect("it has a pad");
        controls.spot(control).expect("and this one").at
    };
    let to_px = |at: [i32; 2]| {
        let [x, y, w, h] = setup.place(SIZE).rect.map(|v| v as f32);
        [x + at[0] as f32 * w / 1280., y + at[1] as f32 * h / 720.]
    };
    let action = spot(&desk, TouchControl::Action);
    assert!(action[1] > 1000, "below the frame: {action:?}");
    desk.contact(1, TouchPhase::Start, to_px(action));
    let mut events = Vec::new();
    desk.drain(&mut events);
    assert_eq!(events, [DeviceEvent::Key(KeyCode::KeyJ, true)]);
    desk.contact(1, TouchPhase::End, to_px(action));

    desk.contact(
        2,
        TouchPhase::Start,
        to_px(spot(&desk, TouchControl::Start)),
    );
    for _ in 0..130 {
        desk.advance(1_000_000_000 / 60);
    }
    assert!(desk.is_adjusting(), "holding Start opens the screen");
    let mut list = DrawList::default();
    desk.draw(&|_| None, &mut list);
    let centre = |at: [i32; 2]| {
        let [x, y] = at.map(fixed::Fx::from_int);
        WorldPos::from_units(x, y)
    };
    let disc = |(_, _, item): &(u32, bool, DrawItem)| matches!(item, DrawItem::Fill { center, shape: FillShape::Ellipse, .. } if *center == centre(action));
    assert!(list.items().iter().any(disc), "the disc is on the button");
}
