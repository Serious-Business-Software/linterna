//! A tool under the runner's own input, whose frames have all of their text before their keys and buttons (contract rule
//! 22).

mod tool_panel_rig;
mod tool_window_rig;

use game::WidgetId;
use runtime::input::{
    ActionMap, DeviceEvent as D, HostEvent, InputBackend, KeyCode, MouseButton, PadId, Rumble,
    RumbleError, RunnerInput, TextEvent, TextReport, default_manifest,
};
use runtime::tool_panel::control;
use std::cell::RefCell;
use std::rc::Rc;
use tool_panel_rig::{JUMPS, VIEWPORT, middle, tool};
use tool_window_rig::Rig;

/// The window's keys and buttons, as `Desktop` hands them over.
#[derive(Clone, Default)]
struct Keys(Rc<RefCell<Vec<HostEvent>>>);

impl InputBackend for Keys {
    fn drain(&mut self, out: &mut Vec<HostEvent>) {
        out.append(&mut self.0.borrow_mut());
    }

    fn rumble(&mut self, _: PadId, _: Rumble) -> Result<(), RumbleError> {
        Err(RumbleError::Unsupported)
    }
}

struct Window {
    rig: Rig<true>,
    input: RunnerInput,
    keys: Keys,
}

impl Window {
    fn new() -> Window {
        let mut rig = Rig::new();
        rig.ask("jump", Some(&tool()));
        let map = ActionMap::from_profile(&default_manifest(), &Default::default()).unwrap();
        let keys = Keys::default();
        let input = RunnerInput::new(map, VIEWPORT).with_adapter(keys.clone());
        Window { rig, input, keys }
    }

    fn device(&mut self, event: D) {
        self.keys.0.borrow_mut().push(HostEvent::Device(event));
    }

    /// A key goes down, with its text.
    fn press(&mut self, key: KeyCode, text: &str) {
        self.input.push_text(TextReport::Key(text.into()));
        self.device(D::Key(key, true));
    }

    /// A frame, and what the game got of it.
    fn frame(&mut self) -> Vec<HostEvent> {
        let rig = &mut self.rig;
        self.input
            .begin_frame_with(|events| *events = rig.frame(events).events);
        self.input.frame_events().to_vec()
    }

    /// A key pressed in one frame and let go in the next, and what the game got of the first.
    fn tap(&mut self, key: KeyCode, text: &str) -> Vec<HostEvent> {
        self.press(key, text);
        let seen = self.frame();
        self.device(D::Key(key, false));
        self.frame();
        seen
    }

    fn click(&mut self, id: WidgetId) {
        let px = middle(self.rig.window.panel().unwrap(), id);
        self.device(D::Pointer(px));
        self.device(D::MouseButton(MouseButton::Left, true));
        self.device(D::MouseButton(MouseButton::Left, false));
        self.frame();
        self.frame();
    }

    fn jumps(&self) -> &serde_json::Value {
        &self.rig.live.config()[1]
    }
}

/// `w` as the game gets it.
fn w() -> [HostEvent; 2] {
    let text = HostEvent::Text(TextEvent::Commit("w".into()));
    [text, HostEvent::Device(D::Key(KeyCode::KeyW, true))]
}

#[test]
fn a_number_is_typed_after_a_click() {
    let mut window = Window::new();
    window.click(control(JUMPS));
    assert_eq!(window.tap(KeyCode::Digit5, "5"), []);
    assert_eq!(window.tap(KeyCode::Enter, "\r"), []);
    assert_eq!(window.jumps(), 5);
    // Its text and its key are both the game's again.
    assert_eq!(window.tap(KeyCode::KeyW, "w"), w());
}

#[test]
fn a_number_is_typed_by_keyboard_alone() {
    for start in [(KeyCode::Enter, "\r"), (KeyCode::Space, " ")] {
        let mut window = Window::new();
        window.rig.window.set_shift(true);
        assert!(window.rig.window.handle_key(KeyCode::F7, true, false));
        window.frame();
        let focus = |window: &Window| window.rig.window.panel().unwrap().tree().focus();
        (0..9).any(|_| {
            window.tap(KeyCode::ArrowDown, "");
            focus(&window) == Some(control(JUMPS))
        });
        window.tap(start.0, start.1);
        assert!(window.rig.window.panel().unwrap().is_typing());
        window.tap(KeyCode::Digit1, "1");
        window.tap(KeyCode::Digit0, "0");
        // Two in one frame.
        window.press(KeyCode::Backspace, "\u{8}");
        window.device(D::Key(KeyCode::Backspace, false));
        window.press(KeyCode::Enter, "\r");
        window.device(D::Key(KeyCode::Enter, false));
        window.frame();
        assert_eq!(window.jumps(), 1);
        window
            .rig
            .live
            .edit_config(tool_panel_rig::config())
            .unwrap();
    }
}

#[test]
fn a_game_gets_its_text_in_the_order_it_always_does() {
    let mut window = Window::new();
    assert_eq!(window.tap(KeyCode::KeyW, "w"), w());
    window.click(control(JUMPS));
    // Ending the typing and typing on in one frame: the key is the game's, and what is typed is not the panel's twice.
    window.tap(KeyCode::Escape, "\u{1b}");
    assert_eq!(window.tap(KeyCode::KeyW, "w"), w());
}
