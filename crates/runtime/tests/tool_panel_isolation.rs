//! What of the host's events reaches the game while a tool is open (contract rule 22, conformance test 8), through the
//! game's own `LiveInput`, and what reaches the panel.

mod tool_panel_rig;

use game::Inputs;
use runtime::input::{DeviceEvent as D, HostEvent, KeyCode, MouseButton, TextEvent, TouchPhase};
use runtime::tool_panel::{PAUSE, PanelFrame, SCROLL, control};
use tool_panel_rig::{
    Files, GHOST, JUMPS, Live, Pad, Panel, VIEWPORT, at, click, device, frame_time, key, left,
    live, middle, typed,
};

/// A window with a tool open, and the game's input behind it.
struct Window {
    _files: Files,
    live: Live<true>,
    panel: Panel<true>,
    pad: Pad,
    frames: u64,
}

impl Window {
    fn new() -> Window {
        let (files, live) = (Files::new(), live());
        let panel = files.open(&live);
        Window {
            _files: files,
            live,
            panel,
            pad: Pad::new(),
            frames: 0,
        }
    }

    fn panel(&mut self, events: &[HostEvent]) -> PanelFrame {
        self.frames += 1;
        let time = frame_time(self.frames);
        let live = &mut self.live;
        self.panel.frame(live, events, VIEWPORT, || time)
    }

    fn passed(&mut self, events: &[HostEvent]) -> Vec<HostEvent> {
        self.panel(events).events
    }

    fn frame(&mut self, events: &[HostEvent]) -> Inputs {
        let events = self.passed(events);
        self.pad.frame(&events)
    }
}

fn touch(id: u64, phase: TouchPhase, px: [f32; 2]) -> HostEvent {
    device(D::Touch { id, phase, px })
}

fn text(text: &str) -> HostEvent {
    HostEvent::Text(TextEvent::Commit(text.into()))
}

/// Every kind of event away from the panel, which is on the right.
#[test]
fn a_script_that_never_touches_the_panel_plays_the_same() {
    let mut window = Window::new();
    let mut without = Pad::new();
    let script = [
        vec![at([100.0, 200.0]), key(KeyCode::ArrowUp, true), text("e")],
        vec![left(true), device(D::WheelLines(2.0))],
        vec![at([150.0, 220.0]), device(D::RawMouseDelta([4.0, 5.0]))],
        vec![
            left(false),
            key(KeyCode::ArrowUp, false),
            device(D::WheelPixels(40.0)),
        ],
        vec![
            device(D::PadConnected(3)),
            touch(9, TouchPhase::Start, [50.0, 60.0]),
        ],
        vec![
            touch(9, TouchPhase::Move, [900.0, 60.0]),
            key(KeyCode::Escape, true),
        ],
        vec![
            touch(9, TouchPhase::End, [900.0, 60.0]),
            device(D::PointerLeft),
        ],
        vec![
            device(D::Focus(false)),
            device(D::Focus(true)),
            at([900.0, 700.0]),
        ],
        vec![
            key(KeyCode::Enter, true),
            device(D::MouseButton(MouseButton::Right, true)),
        ],
    ];
    for (n, events) in script.iter().enumerate() {
        assert_eq!(&window.passed(events), events, "frame {n}");
        assert_eq!(window.pad.frame(events), without.frame(events), "frame {n}");
    }
}

#[test]
fn the_pointer_over_the_panel_stays_where_it_was_for_the_game() {
    let mut window = Window::new();
    let still = window.frame(&[at([100.0, 200.0])]);
    assert!(still.mouse.is_some());
    let over = middle(&window.panel, control(GHOST));
    for events in [
        vec![at(over)],
        vec![device(D::WheelLines(-3.0)), device(D::WheelPixels(99.0))],
        vec![device(D::RawMouseDelta([9.0, 9.0]))],
        vec![left(true)],
        // A press that ends off the panel.
        vec![at([400.0, 300.0]), device(D::WheelLines(5.0))],
        vec![left(false)],
    ] {
        assert_eq!(window.frame(&events), still, "{events:?}");
    }
    assert_ne!(window.frame(&[at([401.0, 300.0])]), still);
}

#[test]
fn a_button_or_touch_the_game_saw_pressed_is_the_games_until_it_is_let_go() {
    let mut window = Window::new();
    let up = window.frame(&[at([100.0, 200.0])]);
    let down = window.frame(&[left(true)]);
    assert_ne!(up, down);
    let over = middle(&window.panel, control(GHOST));
    assert_eq!(window.frame(&[at(over)]), down);
    assert_eq!(window.frame(&[left(false)]), up);

    let drag = [
        touch(1, TouchPhase::Start, [100.0, 100.0]),
        touch(1, TouchPhase::Move, over),
        touch(1, TouchPhase::End, over),
    ];
    assert_eq!(window.passed(&drag), drag);
    let own = [
        touch(2, TouchPhase::Start, over),
        touch(2, TouchPhase::Move, [100.0, 100.0]),
        touch(2, TouchPhase::End, [100.0, 100.0]),
    ];
    assert_eq!(window.passed(&own), []);
}

#[test]
fn typing_a_number_never_reaches_the_game_and_held_keys_are_let_go() {
    let mut window = Window::new();
    let idle = window.frame(&[at([100.0, 200.0])]);
    let moving = window.frame(&[key(KeyCode::ArrowRight, true)]);
    assert_ne!(idle, moving);

    let click = click(&window.panel, control(JUMPS));
    assert_eq!(window.frame(&click), idle, "the held key is let go");
    assert!(window.panel.host().editing());
    let mut events = vec![
        key(KeyCode::ArrowRight, false),
        key(KeyCode::ArrowLeft, true),
    ];
    events.extend(typed(KeyCode::Digit5, "5"));
    assert_eq!(window.passed(&events), []);
    // Escape cancels the typing, and its own release and text are not the game's either.
    assert_eq!(window.passed(&typed(KeyCode::Escape, "\u{1b}")), []);
    assert!(!window.panel.host().editing());
    assert_eq!(window.frame(&[key(KeyCode::ArrowLeft, false)]), idle);
    assert_eq!(window.frame(&[key(KeyCode::ArrowRight, true)]), moving);
}

/// A click and the key after it, all in one frame.
#[test]
fn a_key_after_a_click_in_the_same_frame_is_typed() {
    let mut window = Window::new();
    let mut events = click(&window.panel, control(JUMPS));
    events.extend(typed(KeyCode::Digit8, "8"));
    assert_eq!(window.passed(&events), []);
    let edit = window.panel.host().view().edit().map(|(_, text, _)| text);
    assert_eq!(edit, Some("8"), "it replaced the 3");
    window.passed(&typed(KeyCode::Digit1, "1"));
    window.passed(&typed(KeyCode::Backspace, "\u{8}"));
    let edit = window.panel.host().view().edit().map(|(_, text, _)| text);
    assert_eq!(edit, Some("8"));

    // A press elsewhere ends the typing and is the game's.
    let away = [
        at([100.0, 100.0]),
        left(true),
        key(KeyCode::ArrowLeft, true),
    ];
    assert_eq!(window.passed(&away), away);
    assert!(!window.panel.host().editing());
}

#[test]
fn the_wheel_scrolls_the_panel_and_pause_holds_the_game() {
    let mut window = Window::new();
    let files = &window._files;
    files.write("tools/prefs.json", r#"{"text_scale": 200, "side": "left"}"#);
    window.frames += 60;
    window.passed(&[]);
    assert_eq!(window.panel.host().view().scroll(SCROLL)[1], game::Fx::ZERO);
    let over = middle(&window.panel, SCROLL);
    window.passed(&[at(over), device(D::WheelLines(-9.0))]);
    assert!(window.panel.host().view().scroll(SCROLL)[1] > game::Fx::ZERO);
    assert!(over[0] < 640.0, "now on the left");

    let mut window = Window::new();
    let pause = click(&window.panel, PAUSE);
    assert!(window.panel(&pause).hold);
    let again = click(&window.panel, PAUSE);
    assert!(!window.panel(&again).hold);
}
