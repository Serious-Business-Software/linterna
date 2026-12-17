//! A stick held while the developer console is open reads its real position on the first frame after the console
//! closes (QW2-5c). Pads report axes only when they change, so the controls the console clears each frame are read
//! back from the pads' current positions instead of waiting for the stick to move.

use std::cell::RefCell;
use std::rc::Rc;

use game::Space;
use render::present::Camera;
use runtime::bindings::ActionMap as LegacyMap;
use runtime::input::desktop::{DesktopBackend, PadSnapshot, SnapshotPads};
use runtime::input::{InputBackend, PadAxis, PadButton, PadId, RunnerInput, import_legacy};

fn camera() -> Camera {
    Camera::follow(fixed::WorldPos::default(), 10., 16. / 9.)
}

/// A runner input over polled pads whose state the test sets.
fn runner(pads: Rc<RefCell<Vec<(PadId, PadSnapshot)>>>) -> RunnerInput {
    let source = SnapshotPads::new(move |out| out.extend(pads.borrow().iter().copied()));
    let desktop = DesktopBackend::with_pads(source);
    RunnerInput::from_adapters(
        import_legacy(&LegacyMap::default()).unwrap(),
        [1280, 720],
        [Box::new(desktop) as Box<dyn InputBackend>],
    )
}

/// One runner frame: the console's frames clear the controls after the adapters drain, as the runner does.
fn frame(input: &mut RunnerInput, console_open: bool) -> [i8; 2] {
    input.begin_frame();
    if console_open {
        input.clear_controls();
    }
    input.take_tick_inputs(&camera(), Space::World).players[0].axis
}

#[test]
fn a_stick_held_through_the_console_reads_its_position_after_close() {
    let pads = Rc::new(RefCell::new(Vec::new()));
    let mut held = PadSnapshot::default();
    held.set_axis(PadAxis::LeftX, 1.);
    pads.borrow_mut().push((3, held));
    let mut input = runner(pads.clone());
    assert_eq!(frame(&mut input, false), [1, 0]);

    // The console opens for a few frames; the stick never moves, so the pad reports nothing new.
    for _ in 0..3 {
        assert_eq!(frame(&mut input, true), [0, 0], "cleared while open");
    }
    assert_eq!(
        frame(&mut input, false),
        [1, 0],
        "real position after close"
    );
    assert_eq!(frame(&mut input, false), [1, 0]);

    // A stick pushed while the console is open reads where it is after close; one let go reads centred.
    held.set_axis(PadAxis::LeftX, 0.);
    held.set_axis(PadAxis::LeftY, -1.);
    pads.borrow_mut()[0].1 = held;
    assert_eq!(frame(&mut input, true), [0, 0]);
    assert_eq!(frame(&mut input, false), [0, -1]);
}

#[test]
fn buttons_held_through_the_console_stay_released_after_close() {
    let pads = Rc::new(RefCell::new(Vec::new()));
    let mut held = PadSnapshot::default();
    held.set_button(PadButton::South, true);
    pads.borrow_mut().push((3, held));
    let mut input = runner(pads.clone());
    input.begin_frame();
    assert_ne!(
        input.take_tick_inputs(&camera(), Space::World).players[0].buttons,
        0
    );
    frame(&mut input, true);
    input.begin_frame();
    assert_eq!(
        input.take_tick_inputs(&camera(), Space::World).players[0].buttons,
        0,
        "a button needs a new press after the console, as before"
    );
}
