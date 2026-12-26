//! Resize and fold contract: a phone's touch controls may leave the game's frame, and what the game drew may not.

use game::platform::TouchMode;
use game::{Color, DrawItem, DrawList, Space};
use runtime::input::{TouchDesk, TouchPhase, TouchStore};

struct Nowhere;

impl TouchStore for Nowhere {
    fn load(&self) -> Result<Option<String>, String> {
        Ok(None)
    }
    fn save(&mut self, _: &str) -> Result<(), String> {
        Ok(())
    }
}

/// A list with the game's one item, then what `desk` draws.
fn drawn(desk: &TouchDesk) -> DrawList {
    let mut out = DrawList::default();
    let item = DrawItem::Rect {
        center: Default::default(),
        half: Default::default(),
        color: Color::White,
    };
    out.push_in(Space::Screen, 1, true, item);
    desk.draw(&|_| None, &mut out);
    out
}

#[test]
fn only_the_controls_leave_the_frame() {
    let mut desk = TouchDesk::new(TouchMode::Controls, true, Some(Box::new(Nowhere)));
    desk.set_viewport([1280, 720]);
    // Until a finger lands nothing is shown, and nothing is marked for what draws after.
    let list = drawn(&desk);
    assert_eq!(list.items().len(), 1);
    assert!(!list.is_past_frame(0) && !list.is_past_frame(1));

    desk.contact(1, TouchPhase::Start, [640., 40.]);
    for _ in 0..130 {
        desk.advance(1_000_000_000 / 60);
    }
    assert!(desk.is_adjusting(), "holding Start opens the screen");
    let list = drawn(&desk);
    assert!(list.items().len() > 1 && !list.is_past_frame(0));
    assert!((1..list.items().len()).all(|i| list.is_past_frame(i)));
}
