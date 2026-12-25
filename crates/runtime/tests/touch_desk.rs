//! The touch controls as a host runs them: keys while playing, the adjusting screen by a long hold or a request, and
//! the layout kept in a store (TC-8).

use std::cell::RefCell;
use std::rc::Rc;

use game::platform::TouchMode;
use game::touch_controls::TouchControl;
use game::{DrawList, Screen, ScreenSetup};
use runtime::input::{DeviceEvent, KeyCode, TouchDesk, TouchPhase, TouchStore};

/// A store the test can look into. With `true` it refuses every call.
#[derive(Clone, Default)]
struct Shelf(Rc<RefCell<Option<String>>>, bool);

impl TouchStore for Shelf {
    fn load(&self) -> Result<Option<String>, String> {
        match self.1 {
            true => Err("the shelf is locked".into()),
            false => Ok(self.0.borrow().clone()),
        }
    }
    fn save(&mut self, text: &str) -> Result<(), String> {
        if self.1 {
            return Err("the shelf is locked".into());
        }
        *self.0.borrow_mut() = Some(text.to_owned());
        Ok(())
    }
}

fn desk(mode: TouchMode, shelf: &Shelf) -> TouchDesk {
    let mut desk = TouchDesk::new(mode, true, Some(Box::new(shelf.clone())));
    desk.set_viewport([1280, 720]);
    desk
}

fn keys(desk: &mut TouchDesk) -> Vec<(KeyCode, bool)> {
    let mut out = Vec::new();
    desk.drain(&mut out);
    let key = |event| match event {
        DeviceEvent::Key(code, down) => (code, down),
        other => panic!("{other:?} is not a key"),
    };
    out.into_iter().map(key).collect()
}

const SECOND: u64 = 1_000_000_000;

/// `seconds` of 60 frames each.
fn wait(desk: &mut TouchDesk, seconds: f64) {
    for _ in 0..(seconds * 60.) as u32 {
        desk.advance(SECOND / 60);
    }
}

fn tap(desk: &mut TouchDesk, at: [f32; 2]) {
    desk.contact(7, TouchPhase::Start, at);
    desk.contact(7, TouchPhase::End, at);
}

const START: [f32; 2] = [640., 40.];
/// Buttons of the adjusting screen on a 1280 by 720 screen.
const SWAP: [f32; 2] = [840., 310.];
const DONE: [f32; 2] = [640., 508.];

#[test]
fn holding_start_alone_opens_the_screen_and_lets_the_key_go() {
    let mut desk = desk(TouchMode::Controls, &Shelf::default());
    assert!(desk.contact(1, TouchPhase::Start, START));
    assert_eq!(keys(&mut desk), [(KeyCode::Space, true)]);
    wait(&mut desk, 1.9);
    assert!(!desk.is_adjusting());
    wait(&mut desk, 0.2);
    assert!(desk.is_adjusting());
    assert!(desk.holds_off());
    assert_eq!(keys(&mut desk), [(KeyCode::Space, false)]);
    // The finger that opened it does nothing until it lifts.
    assert!(!desk.contact(1, TouchPhase::Move, SWAP));
    assert!(!desk.contact(1, TouchPhase::End, SWAP));
    assert_eq!(keys(&mut desk), []);
}

#[test]
fn a_second_finger_a_short_hold_or_another_button_opens_nothing() {
    let mut desk = desk(TouchMode::Controls, &Shelf::default());
    desk.contact(1, TouchPhase::Start, START);
    wait(&mut desk, 1.);
    desk.contact(2, TouchPhase::Start, [1100., 600.]);
    wait(&mut desk, 3.);
    desk.contact(2, TouchPhase::End, [1100., 600.]);
    wait(&mut desk, 3.);
    desk.contact(1, TouchPhase::End, START);
    desk.contact(3, TouchPhase::Start, [1100., 600.]);
    wait(&mut desk, 3.);
    desk.contact(3, TouchPhase::End, [1100., 600.]);
    desk.contact(4, TouchPhase::Start, START);
    // One frame that took a minute is not a long hold.
    desk.advance(60 * SECOND);
    assert!(!desk.is_adjusting());
}

#[test]
fn pause_opens_it_where_the_game_draws_the_buttons() {
    let mut dual = desk(TouchMode::DualControls, &Shelf::default());
    dual.contact(1, TouchPhase::Start, [1192., 124.]);
    wait(&mut dual, 2.1);
    assert!(dual.is_adjusting());
    let mut pinball = desk(TouchMode::Pinball, &Shelf::default());
    pinball.set_viewport([720, 1280]);
    pinball.set_screen(ScreenSetup {
        screen: Screen::PORTRAIT,
        ..ScreenSetup::default()
    });
    // Holding the plunger down is ordinary play.
    pinball.contact(1, TouchPhase::Start, [646., 1212.]);
    wait(&mut pinball, 3.);
    assert!(!pinball.is_adjusting());
    pinball.contact(1, TouchPhase::End, [646., 1212.]);
    pinball.contact(2, TouchPhase::Start, [668., 146.]);
    wait(&mut pinball, 2.1);
    assert!(pinball.is_adjusting());
}

#[test]
fn a_changed_layout_is_kept_and_read_the_next_time() {
    let shelf = Shelf::default();
    let mut first = desk(TouchMode::Controls, &shelf);
    first.show();
    first.request();
    tap(&mut first, SWAP);
    assert!(first.take_changed());
    assert_eq!(*shelf.0.borrow(), None, "not before Done");
    tap(&mut first, DONE);
    assert!(!first.is_adjusting());
    assert!(first.holds_off(), "the frame after Done has no input");
    assert!(!first.holds_off());
    let mut next = desk(TouchMode::Controls, &shelf);
    next.contact(1, TouchPhase::Start, [300., 500.]);
    assert_eq!(keys(&mut next), [(KeyCode::KeyJ, true)]);
    let stick = next.controls().and_then(|c| c.spot(TouchControl::Stick));
    assert_eq!(stick.map(|s| s.at), Some([1100, 560]));
    assert_eq!(next.take_problems(), [""; 0]);
}

#[test]
fn a_finger_still_down_after_done_plays_nothing() {
    let mut desk = desk(TouchMode::Controls, &Shelf::default());
    desk.show();
    desk.request();
    desk.contact(1, TouchPhase::Start, [1160., 600.]);
    desk.finish();
    assert!(!desk.contact(1, TouchPhase::Move, [1160., 600.]));
    assert_eq!(keys(&mut desk), []);
    assert!(!desk.contact(1, TouchPhase::End, [1160., 600.]));
    assert!(desk.contact(1, TouchPhase::Start, [1160., 600.]));
    assert_eq!(keys(&mut desk), [(KeyCode::KeyJ, true)]);
}

#[test]
fn leaving_the_app_saves_and_drops_every_finger() {
    let shelf = Shelf::default();
    let mut desk = desk(TouchMode::Controls, &shelf);
    desk.show();
    desk.request();
    desk.contact(1, TouchPhase::Start, [1160., 600.]);
    desk.contact(1, TouchPhase::Move, [1000., 600.]);
    desk.leave();
    assert!(desk.is_adjusting(), "the player comes back to it");
    assert!(shelf.0.borrow().is_some());
    tap(&mut desk, DONE);
    assert!(!desk.is_adjusting(), "the old finger is not waited for");
}

#[test]
fn controls_that_are_hidden_or_may_not_change_stay_as_they_are() {
    let mut hidden = desk(TouchMode::Controls, &Shelf::default());
    hidden.request();
    assert!(!hidden.is_adjusting());
    let shelf = Shelf::default();
    *shelf.0.borrow_mut() = Some(r#"{"version": 1, "swapped": true}"#.into());
    let mut fixed = TouchDesk::new(TouchMode::Controls, false, Some(Box::new(shelf)));
    fixed.contact(1, TouchPhase::Start, START);
    wait(&mut fixed, 3.);
    fixed.request();
    assert!(!fixed.is_adjusting());
    assert!(!fixed.controls().expect("a pad").swapped);
}

#[test]
fn a_mode_whose_fingers_are_the_games_own_keeps_every_one_of_them() {
    for mode in [
        TouchMode::Pointer,
        TouchMode::PointerAndPinch,
        TouchMode::Fingers,
    ] {
        let mut desk = desk(mode, &Shelf::default());
        // Alone on the spot where Start would be, for longer than the hold, and then with four more.
        assert!(desk.contact(1, TouchPhase::Start, START));
        wait(&mut desk, 3.);
        desk.request();
        for id in 2..=5 {
            assert!(desk.contact(id, TouchPhase::Start, [id as f32 * 200., 600.]));
        }
        for id in 1..=5 {
            assert!(desk.contact(id, TouchPhase::Move, [id as f32 * 200., 500.]));
            assert!(desk.contact(id, TouchPhase::End, [id as f32 * 200., 500.]));
        }
        assert!(!desk.is_adjusting() && !desk.is_shown() && !desk.holds_off());
        assert_eq!((keys(&mut desk), desk.controls()), (vec![], None));
    }
}

#[test]
fn a_store_that_fails_is_reported_and_the_layout_still_works() {
    let mut desk = desk(TouchMode::Controls, &Shelf(Rc::default(), true));
    assert_eq!(desk.take_problems(), ["the shelf is locked"]);
    desk.show();
    desk.request();
    tap(&mut desk, SWAP);
    tap(&mut desk, DONE);
    assert_eq!(desk.take_problems(), ["the shelf is locked"]);
    assert!(desk.controls().expect("a pad").swapped);
}

#[test]
fn the_screen_is_drawn_over_the_controls() {
    let mut desk = desk(TouchMode::Controls, &Shelf::default());
    desk.show();
    let count = |desk: &TouchDesk| {
        let mut list = DrawList::default();
        desk.draw(&|_| None, &mut list);
        list.items().len()
    };
    let playing = count(&desk);
    assert_eq!(playing, 4);
    desk.request();
    assert!(count(&desk) > playing);
}
