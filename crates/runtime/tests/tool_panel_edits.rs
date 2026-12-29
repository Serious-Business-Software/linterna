//! Edits made in the panel, through host events (contract rules 5 to 8 and 14 to 16, conformance tests 5 and 8).

mod tool_panel_rig;

use game::WidgetId;
use runtime::input::{HostEvent, KeyCode};
use runtime::tool_panel::{PanelFrame, REDO, RESTART, REVERT, UNDO, control, option, stepper};
use serde_json::{Value, json};
use std::time::Duration;
use tool_panel_rig::{
    Files, GHOST, JUMPS, Live, MODE, Pad, Panel, SPEED, VIEWPORT, at, click, config, frame_time,
    left, live, middle, typed,
};

struct Window<const TUNES: bool> {
    files: Files,
    live: Live<TUNES>,
    panel: Panel<TUNES>,
    frames: u64,
}

impl<const TUNES: bool> Window<TUNES> {
    /// A tool open on a game 100 ticks in.
    fn new() -> Window<TUNES> {
        let (files, mut live) = (Files::new(), live());
        let inputs = Pad::new().frame(&typed(KeyCode::ArrowRight, "")[..1]);
        for _ in 0..100 {
            live.step(&inputs);
        }
        Window {
            panel: files.open(&live),
            files,
            live,
            frames: 0,
        }
    }

    fn frame(&mut self, events: &[HostEvent]) -> PanelFrame {
        self.frames += 1;
        let time = frame_time(self.frames);
        let live = &mut self.live;
        self.panel.frame(live, events, VIEWPORT, || time)
    }

    fn click(&mut self, id: WidgetId) -> PanelFrame {
        let events = click(&self.panel, id);
        self.frame(&events)
    }

    fn text(&self) -> String {
        self.panel.tree().describe()
    }

    fn edits(&self) -> Vec<(String, Value, Value)> {
        let edits = self.panel.history().since_open().into_iter();
        edits.map(|e| (e.path, e.old, e.new)).collect()
    }
}

/// `n` pixels to the right of the middle of the speed slider.
fn beside<const TUNES: bool>(window: &Window<TUNES>, n: i32) -> [f32; 2] {
    let [x, y] = middle(&window.panel, control(SPEED));
    // The bar is below the label.
    [x + n as f32, y + 10.0]
}

#[test]
fn each_kind_of_block_edits_its_value() {
    let mut window = Window::<true>::new();
    let state = window.live.session().state().at;
    assert!(window.click(control(GHOST)).retuned);
    window.click(option(MODE, 1));
    window.click(stepper(JUMPS)[1]);
    assert_eq!(window.live.config(), &json!([31457, 4, true, "fast"]));
    window.click(control(JUMPS));
    window.frame(&typed(KeyCode::Digit9, "9"));
    window.frame(&typed(KeyCode::Enter, "\r"));
    assert_eq!(window.live.config(), &json!([31457, 9, true, "fast"]));
    assert_eq!(window.live.session().tick_index(), 100);
    assert_eq!(window.live.session().state().at, state, "nobody jumped");
    assert_eq!(window.files.config_text(), config().to_string());
    assert!(window.text().contains("Live edit"));
}

#[test]
fn a_drag_that_tries_600_values_is_one_edit() {
    let mut window = Window::<true>::new();
    let start = beside(&window, 0);
    window.frame(&[at(start), left(true)]);
    let mut seen = Vec::new();
    for n in 0..600 {
        let to = beside(&window, (n * 37 % 240) - 120);
        assert_eq!(window.frame(&[at(to)]).events, []);
        window.live.step(&Default::default());
        let speed = window.live.session().state().config.0;
        if seen.last() != Some(&speed) {
            seen.push(speed);
        }
        assert_eq!(window.edits(), [], "the edit ends with the drag");
    }
    assert_eq!(seen.len(), 600, "each was tried as it came");
    let to = beside(&window, 40);
    window.frame(&[at(to), left(false)]);
    let edits = window.edits();
    assert_eq!(edits.len(), 1);
    assert_eq!((&edits[0].0[..], &edits[0].1), ("/0", &json!(31457)));
    assert_eq!(window.live.config()[0], edits[0].2);

    window.click(UNDO);
    assert_eq!(window.live.config(), &config());
    assert!(!window.panel.history().can_undo(), "one step");
    window.click(REDO);
    assert_eq!(window.live.config()[0], edits[0].2);
    window.click(REVERT);
    assert_eq!(window.live.config(), &config());
    assert!(window.panel.history().can_undo());
}

/// Rule 6: an edit that ends where it began is dropped, and the game goes back to the value it had.
#[test]
fn a_drag_back_to_where_it_began_is_no_edit() {
    let mut window = Window::<true>::new();
    let start = beside(&window, 0);
    window.frame(&[at(start), left(true), left(false)]);
    let before = window.live.config().clone();
    let edits = window.edits();
    window.frame(&[left(true)]);
    let away = beside(&window, 50);
    window.frame(&[at(away)]);
    assert_ne!(window.live.config(), &before);
    window.frame(&[at(start)]);
    window.frame(&[left(false)]);
    assert_eq!(window.live.config(), &before);
    assert_eq!(window.edits(), edits);
}

/// Conformance test 5 in the panel: the history, the file and the game stay, and the message is in the tree.
#[test]
fn a_refused_value_changes_nothing_and_says_why() {
    for undo_first in [false, true] {
        let mut window = Window::<true>::new();
        if undo_first {
            window.click(stepper(JUMPS)[1]);
            window.click(UNDO);
        }
        let history = window.panel.history().clone();
        let hash = window.live.session().hash();
        window.click(control(JUMPS));
        window.frame(&typed(KeyCode::Digit7, "7"));
        window.frame(&typed(KeyCode::Enter, "\r"));
        assert_eq!(window.panel.history(), &history);
        assert_eq!(window.live.config(), &config());
        assert_eq!(window.live.session().hash(), hash);
        assert_eq!(window.files.config_text(), config().to_string());
        assert!(window.text().contains("7 is unlucky"), "{}", window.text());

        // A number outside the block's bounds never gets to the game.
        window.click(control(JUMPS));
        window.frame(&typed(KeyCode::Digit1, "11"));
        window.frame(&typed(KeyCode::Enter, "\r"));
        assert!(window.text().contains("must be at most 10"));
        assert_eq!(window.panel.history(), &history);

        window.click(stepper(JUMPS)[1]);
        assert!(!window.text().contains("must be at most"), "accepted");
    }
}

/// The game took values on the way to the one it refuses, and goes back to the one before the drag.
#[test]
fn a_drag_that_ends_on_a_refused_value_is_given_back() {
    let mut window = Window::<true>::new();
    let slider = json!({"title": "T", "game": "bench", "blocks": [{"slider": "/1", "label": "Jumps", "as": "int",
        "min": "0", "max": "10", "step": "1"}]});
    let slider = tools::Tool::parse(&slider.to_string()).unwrap();
    window.panel = window.files.open_tool(slider, &window.live).unwrap();
    let start = beside(&window, 0);
    window.frame(&[at(start), left(true)]);
    assert_eq!(window.live.config()[1], json!(5));
    for n in 0..160 {
        if window.text().contains("Jumps: 7") {
            break;
        }
        let to = beside(&window, n);
        window.frame(&[at(to)]);
    }
    assert_eq!(window.live.config()[1], json!(6), "the last one it took");
    assert!(window.text().contains("7 is unlucky"));
    window.frame(&[left(false)]);
    assert_eq!(window.live.config(), &config());
    assert_eq!(window.edits(), []);
    assert!(!window.panel.history().can_undo());
    assert!(window.text().contains("7 is unlucky"));
    assert!(window.text().contains("Jumps: 3"));
}

/// Rule 6: a try over 8 ms is the tool's last one until a drag ends.
#[test]
fn a_slow_try_is_the_last_until_the_drag_ends() {
    let mut window = Window::<true>::new();
    let slow = |window: &mut Window<true>, events: &[HostEvent]| {
        let mut time = Duration::from_secs(window.frames);
        window.frames += 1;
        let (panel, live) = (&mut window.panel, &mut window.live);
        panel.frame(live, events, VIEWPORT, || {
            time += Duration::from_millis(9);
            time
        });
    };
    let [first, second] = [30, 60].map(|n| beside(&window, n));
    slow(&mut window, &[at(first), left(true)]);
    let tried = window.live.config().clone();
    assert_ne!(tried, config());
    slow(&mut window, &[at(second)]);
    assert_eq!(window.live.config(), &tried);
    slow(&mut window, &[left(false)]);
    assert_ne!(window.live.config(), &tried);
    assert_eq!(window.edits().len(), 1);
}

/// Rules 14 and 15: without `retune` a drag reaches the game when it ends, by running its inputs again.
#[test]
fn a_game_that_does_not_retune_runs_again() {
    let mut window = Window::<false>::new();
    let ran = window.live.session().tick_index();
    let to = beside(&window, 40);
    let frame = window.frame(&[at(to), left(true)]);
    assert!(!frame.retuned && !frame.hold);
    assert_eq!(window.live.config(), &config());

    // Each look at the clock is 9 ms after the last, so a frame has time for one tick.
    let mut time = Duration::from_secs(100);
    let mut one_tick = |window: &mut Window<false>, events: &[HostEvent]| {
        let (panel, live) = (&mut window.panel, &mut window.live);
        panel.frame(live, events, VIEWPORT, || {
            time += Duration::from_millis(9);
            time
        })
    };
    assert!(one_tick(&mut window, &[left(false)]).hold);
    assert!(window.text().contains("Running again: 1 of 100"));
    assert_eq!(window.edits().len(), 1);
    assert!(one_tick(&mut window, &[]).hold);
    assert!(window.text().contains("Running again: 2 of 100"));
    // With time to spare the rest runs at once.
    assert!(!window.frame(&[]).hold);
    assert!(window.live.take_cycled());
    assert_eq!(window.live.session().tick_index(), ran);
    assert_eq!(window.live.config()[0], window.edits()[0].2);
    assert!(!window.text().contains("Running again"));
    assert!(!window.text().contains("Live edit"), "an ordinary run");

    // "Restart instead" starts at tick 0 on the new config.
    let ghost = click(&window.panel, control(GHOST));
    assert!(one_tick(&mut window, &ghost).hold);
    let restart = click(&window.panel, RESTART);
    assert!(!one_tick(&mut window, &restart).hold);
    assert_eq!(window.live.session().tick_index(), 0);
    assert_eq!(window.live.config()[2], json!(true));
}

#[test]
fn tools_are_in_debug_builds_and_in_release_builds_with_the_feature() {
    let expected = cfg!(debug_assertions) || cfg!(feature = "tuning-tools");
    assert_eq!(
        std::hint::black_box(runtime::tool_panel::AVAILABLE),
        expected,
        "on in debug builds or with the tuning-tools feature, off otherwise"
    );
}
