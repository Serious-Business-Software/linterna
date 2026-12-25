//! The panel by keyboard alone, and what is held as it opens (contract rules 6, 22 and 24a).

mod tool_panel_rig;

use game::WidgetId;
use runtime::input::{HostEvent, KeyCode as K};
use runtime::tool_panel::{PAUSE, PanelFrame, SCROLL, UNDO, control, option};
use serde_json::json;
use std::time::Duration;
use tool_panel_rig::{
    Files, GHOST, JUMPS, Live, MODE, Panel, SPEED, VIEW, VIEWPORT, config, key, left, live, middle,
    typed,
};

struct Window {
    files: Files,
    live: Live<true>,
    panel: Panel<true>,
    ms: u64,
}

impl Window {
    fn new() -> Window {
        let (files, live) = (Files::new(), live());
        let panel = files.open(&live);
        Window {
            files,
            live,
            panel,
            ms: 0,
        }
    }

    fn after(&mut self, ms: u64, events: &[HostEvent]) -> PanelFrame {
        self.ms += ms;
        let time = Duration::from_millis(self.ms);
        let live = &mut self.live;
        self.panel.frame(live, events, VIEWPORT, || time)
    }

    /// Presses a key and lets it go in one frame. None of it is the game's.
    fn press(&mut self, code: K) {
        let events = [key(code, true), key(code, false)];
        assert_eq!(self.after(16, &events).events, [], "{code:?}");
    }

    fn focus(&self) -> Option<WidgetId> {
        self.panel.tree().focus()
    }

    /// Tabs to `id`, in at most one round.
    fn tab_to(&mut self, id: WidgetId) {
        for _ in 0..=self.panel.tree().focus_order().len() {
            if self.focus() == Some(id) {
                return;
            }
            self.press(K::Tab);
        }
        panic!("{id:?} has no tab stop");
    }
}

#[test]
fn the_keys_are_the_games_until_the_panel_takes_them() {
    let mut window = Window::new();
    let right = [key(K::ArrowRight, true)];
    assert_eq!(window.after(16, &right).events, right);
    window.panel.take_keys(true);
    let released = window.after(16, &[]).events;
    assert_eq!(released, [key(K::ArrowRight, false)]);
    assert_eq!(window.after(16, &typed(K::KeyQ, "q")).events, []);
    assert_eq!(window.after(16, &[key(K::ArrowRight, false)]).events, []);

    window.press(K::Escape);
    assert!(!window.panel.has_keys());
    assert_eq!(window.after(16, &right).events, right);
}

#[test]
fn every_control_works_by_keyboard() {
    let mut window = Window::new();
    window.panel.take_keys(true);
    window.after(16, &[]);
    assert!(window.focus().is_some());
    window.tab_to(control(GHOST));
    window.press(K::Space);
    window.tab_to(option(MODE, 1));
    window.press(K::Enter);
    window.tab_to(control(JUMPS));
    window.press(K::ArrowRight);
    assert_eq!(window.live.config(), &json!([31457, 4, true, "fast"]));
    window.press(K::Enter);
    let frame = window.after(16, &typed(K::Digit9, "9"));
    assert_eq!(frame.events, []);
    window.press(K::Enter);
    window.tab_to(control(SPEED));
    window.press(K::ArrowLeft);
    assert_eq!(window.live.config(), &json!([30802, 9, true, "fast"]));
    window.after(16, &[key(K::ShiftLeft, true)]);
    window.press(K::ArrowRight);
    window.after(16, &[key(K::ShiftLeft, false)]);
    assert_eq!(window.live.config()[0], json!(37356), "ten steps");
    window.tab_to(UNDO);
    (0..6).for_each(|_| window.press(K::Enter));
    assert_eq!(window.live.config(), &config());
    window.tab_to(PAUSE);
    window.press(K::Space);
    assert!(window.after(16, &[]).hold);
}

/// Rule 6: a key repeat run is one edit, made when it ends.
#[test]
fn a_held_arrow_key_is_one_edit() {
    let mut window = Window::new();
    window.panel.take_keys(true);
    window.after(16, &[]);
    window.tab_to(control(SPEED));
    window.after(16, &[key(K::ArrowRight, true)]);
    let first = window.live.config().clone();
    assert_eq!(first[0], json!(32113), "step 39 is tried at once");
    window.after(300, &[]);
    assert_eq!(window.live.config(), &first, "not repeating yet");
    for _ in 0..20 {
        window.after(100, &[]);
    }
    assert_eq!(window.panel.history().since_open(), []);
    window.after(16, &[key(K::ArrowRight, false)]);
    let edits = window.panel.history().since_open();
    assert_eq!(edits.len(), 1);
    assert_eq!(edits[0].new, json!(45220), "step 59");
    window.tab_to(UNDO);
    window.press(K::Enter);
    assert_eq!(window.live.config(), &config());
}

/// Rule 24a's extremes: the focus is always on the screen.
#[test]
fn the_focus_stays_in_view_at_every_size() {
    for (width, scale) in [(240, 200), (640, 200), (240, 100), (360, 150)] {
        let mut window = Window::new();
        let prefs = json!({"width": width, "text_scale": scale}).to_string();
        window.files.write("tools/prefs.json", &prefs);
        window.panel.take_keys(true);
        window.after(1000, &[]);
        for _ in 0..window.panel.tree().focus_order().len() {
            window.press(K::Tab);
            window.after(16, &[]);
            let (layout, _) = window.panel.host().layout(window.panel.tree(), &VIEW);
            let [_, top, _, height] = layout.rect(SCROLL).unwrap().to_px();
            let [_, y, _, h] = layout.rect(window.focus().unwrap()).unwrap().to_px();
            assert!(
                y >= top && y + h <= top + height,
                "{width} at {scale}: {y} {h}"
            );
        }
    }
}

#[test]
fn a_panel_that_opens_under_the_pointer_has_it() {
    let mut window = Window::new();
    let over = middle(&window.panel, control(JUMPS));
    let held = vec![K::ArrowRight];
    window.panel.holding(Some(over), VIEWPORT, held);
    let events = window.after(16, &[left(true), left(false)]).events;
    assert_eq!(events, [key(K::ArrowRight, false)]);
    assert!(window.panel.host().editing());
}

/// Another screen moves the panel, and the presses on it.
#[test]
fn it_follows_the_games_screen() {
    let mut window = Window::new();
    let setup = game::ScreenSetup {
        screen: game::Screen::new(2560, 1440),
        ..Default::default()
    };
    window.panel.set_screen(setup);
    window.after(16, &[]);
    let [x, y] = middle(&window.panel, control(GHOST));
    assert!(x > 2200.0);
    // The drawable is half as large as that screen.
    let at = tool_panel_rig::at([x / 2.0, y / 2.0]);
    assert_eq!(window.after(16, &[at, left(true), left(false)]).events, []);
    assert_eq!(window.live.config()[2], json!(true));
}

/// The key that starts the typing is not typed, even when its text comes a frame later.
#[test]
fn space_starts_typing_without_a_space() {
    let mut window = Window::new();
    window.panel.take_keys(true);
    window.after(16, &[]);
    window.tab_to(control(JUMPS));
    let [down, text, up] = typed(K::Space, " ");
    window.after(16, &[down, up]);
    assert_eq!(window.after(16, &[text]).events, []);
    let shown = window.panel.host().view().edit().unwrap().1;
    assert_eq!(shown, "3");
}

/// Rule 9: a value stops moving once the panel asks, or loses its session, though its arrow key is still down.
#[test]
fn a_held_arrow_key_ends_when_the_panel_is_left() {
    for loaded in [false, true] {
        let mut window = Window::new();
        window.panel.take_keys(true);
        window.after(16, &[]);
        window.tab_to(control(SPEED));
        window.press(K::ArrowRight);
        window.after(16, &[key(K::ArrowRight, true)]);
        let may_close = match loaded {
            true => window.panel.save_loaded(),
            false => window.panel.leave(&mut window.live),
        };
        assert!(!may_close);
        let config = window.live.config().clone();
        (0..5).for_each(|_| _ = window.after(500, &[]));
        assert_eq!(window.live.config(), &config, "loaded: {loaded}");
    }
}
