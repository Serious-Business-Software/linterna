//! Scripted registrations for gestures and focused text.

#[allow(dead_code)]
mod input_fixture;
#[allow(dead_code)]
mod input_resolver;
#[allow(dead_code)]
mod input_script;
#[allow(dead_code)]
mod input_touch_source;
mod input_touch_text_cases;

use input_fixture::{VIEWPORT, fixture};
use input_script::Script;
use input_touch_source::{TouchSource, touch_fixture};
use input_touch_text_cases::{TextDriver, catch_up_cases, text_cases, touch_cases};
use runtime::input::HostEvent;

impl TextDriver for Script {
    fn enqueue(&mut self, events: Vec<HostEvent>) {
        self.push(events);
    }

    fn native_text(&mut self, ime: Option<&str>, platform: Option<&str>) {
        Script::native_text(self, ime, platform);
    }
}

#[test]
fn catch_up_keeps_levels_and_drains_impulses_once() {
    catch_up_cases(
        &mut touch_fixture(),
        &mut TouchSource::new(VIEWPORT, VIEWPORT),
    );
}

#[test]
fn touch_tap_drag_and_pinch_are_exclusive() {
    touch_cases(
        &mut touch_fixture(),
        &mut TouchSource::new([1280, 800], [2560, 1600]),
    );
}

#[test]
fn text_never_becomes_a_game_action() {
    text_cases(&mut fixture(), &mut Script::new());
}
