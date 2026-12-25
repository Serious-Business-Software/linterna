//! The screen that adjusts the touch controls: dragging controls and pressing the panel's buttons (TC-5).

use game::platform::TouchMode;
use game::touch_controls::{TouchControl, TouchControls, TouchLayout};
use game::{Screen, ScreenView};
use runtime::input::{TouchEditor, TouchPhase};

const LANDSCAPE: Screen = Screen::LANDSCAPE;

fn editor() -> TouchEditor {
    let view = LANDSCAPE.frame_view();
    TouchEditor::new(TouchMode::Controls, TouchLayout::default(), LANDSCAPE, view)
}

fn drag(editor: &mut TouchEditor, from: [f32; 2], to: [f32; 2]) {
    editor.contact(1, TouchPhase::Start, from);
    editor.contact(1, TouchPhase::Move, to);
    editor.contact(1, TouchPhase::End, to);
}

fn tap(editor: &mut TouchEditor, at: [f32; 2]) {
    editor.contact(1, TouchPhase::Start, at);
    editor.contact(1, TouchPhase::End, at);
}

fn at(editor: &TouchEditor, control: TouchControl) -> [i32; 2] {
    let (size, view) = (LANDSCAPE.size, LANDSCAPE.frame_view());
    let controls = TouchControls::resolve(TouchMode::Controls, size, view, editor.layout());
    controls.spot(control).expect("the pad has it").at
}

/// The middles of the panel's buttons while it is in the middle of a 1280 by 720 screen, whose rows are 99 pixels.
const SMALLER: [f32; 2] = [440., 310.];
const BIGGER: [f32; 2] = [640., 310.];
const SWAP: [f32; 2] = [840., 310.];
const FAINTER: [f32; 2] = [440., 409.];
const CLEARER: [f32; 2] = [640., 409.];
const RESET: [f32; 2] = [840., 409.];
const DONE: [f32; 2] = [640., 508.];
const TITLE: [f32; 2] = [640., 211.];

#[test]
fn a_control_follows_the_finger_and_a_tap_moves_nothing() {
    let mut editor = editor();
    tap(&mut editor, [1150., 590.]);
    assert!(editor.layout().is_default());
    drag(&mut editor, [1150., 590.], [1050., 490.]);
    assert_eq!(at(&editor, TouchControl::Action), [1060, 500]);
    drag(&mut editor, [1060., 500.], [5000., 5000.]);
    assert_eq!(at(&editor, TouchControl::Action), [1240, 680], "kept in");
}

#[test]
fn the_buttons_change_the_control_that_was_touched_last() {
    let mut editor = editor();
    let size = |e: &TouchEditor, control| e.layout().change(control).size;
    tap(&mut editor, BIGGER);
    assert_eq!(size(&editor, TouchControl::Stick), 110, "the first control");
    tap(&mut editor, [1160., 600.]);
    tap(&mut editor, SMALLER);
    tap(&mut editor, SMALLER);
    assert_eq!(size(&editor, TouchControl::Action), 80);
    for _ in 0..20 {
        tap(&mut editor, BIGGER);
    }
    assert_eq!(size(&editor, TouchControl::Action), 200);
    assert_eq!(size(&editor, TouchControl::Stick), 110);
}

#[test]
fn fading_swapping_and_resetting_change_every_control() {
    let mut editor = editor();
    for _ in 0..12 {
        tap(&mut editor, FAINTER);
    }
    assert_eq!(editor.layout().opacity(), 20);
    tap(&mut editor, CLEARER);
    assert_eq!(editor.layout().opacity(), 30);
    tap(&mut editor, SWAP);
    assert_eq!(at(&editor, TouchControl::Stick), [1100, 560]);
    tap(&mut editor, RESET);
    assert!(editor.layout().is_default());
}

#[test]
fn a_finger_that_slides_off_a_button_does_not_press_it() {
    let mut editor = editor();
    drag(&mut editor, DONE, [640., 700.]);
    assert!(!editor.is_done());
    editor.contact(1, TouchPhase::Start, DONE);
    editor.contact(2, TouchPhase::Start, SWAP);
    editor.contact(2, TouchPhase::End, SWAP);
    editor.contact(1, TouchPhase::Cancel, DONE);
    assert!(editor.layout().is_default(), "one finger at a time");
    assert!(!editor.is_done());
    tap(&mut editor, DONE);
    assert!(editor.is_done());
}

#[test]
fn the_panel_moves_by_its_title_and_never_leaves_the_screen() {
    let mut editor = editor();
    drag(&mut editor, TITLE, [640., 5000.]);
    let lowest = 720. - 99. / 2.;
    tap(&mut editor, [SWAP[0], lowest - 2. * 99.]);
    assert!(editor.layout().swapped);
    // The screen is now half as wide and the panel is still all on it.
    editor.set_view(ScreenView {
        left: 0,
        top: 0,
        right: 640,
        bottom: 720,
    });
    tap(&mut editor, [320., lowest]);
    assert!(editor.is_done());
}

#[test]
fn every_button_is_on_a_screen_too_low_for_the_whole_panel() {
    let small = Screen::new(320, 160).min_points(100, 50);
    let view = small.frame_view();
    let layout = TouchLayout::default();
    let mut editor = TouchEditor::new(TouchMode::Controls, layout, small, view);
    tap(&mut editor, [160., 140.]);
    assert!(editor.is_done());
}
