//! Apply, leaving with unapplied edits and changes on disk, as far as the panel goes (contract rules 9, 10 and 12).
//! The test does the file's reading and writing, as the window will.

mod tool_panel_rig;

use game::WidgetId;
use runtime::input::DeviceEvent;
use runtime::launch::LiveEdit;
use runtime::tool_panel::{
    APPLY, Ask, CANCEL, DISCARD, DONE, SCROLL, UNDO, answers, control, option, stepper,
};
use serde_json::{Value, json};
use tool_panel_rig::{
    Files, GHOST, JUMPS, Live, MODE, Panel, VIEW, VIEWPORT, at, click, config, device, frame_time,
    live, middle,
};

struct Window {
    files: Files,
    live: Live<true>,
    panel: Panel<true>,
    frames: u64,
}

impl Window {
    fn new() -> Window {
        let (files, live) = (Files::new(), live());
        // Not as the engine would write it, so that any other change shows.
        files.write("config.json", "[31457,\n 3, false,  \"slow\"]\n");
        let panel = files.open(&live);
        Window {
            files,
            live,
            panel,
            frames: 0,
        }
    }

    /// Clicks `id`, once the wheel has brought it into view.
    fn click(&mut self, id: WidgetId) -> Vec<Ask> {
        let over = at(middle(&self.panel, SCROLL));
        while middle(&self.panel, id)[1] > 640.0 {
            let turn = device(DeviceEvent::WheelLines(-1.0));
            self.frames += 1;
            let time = frame_time(self.frames);
            let live = &mut self.live;
            self.panel
                .frame(live, &[over.clone(), turn], VIEWPORT, || time);
            assert!(self.frames < 1000, "{id:?} is out of reach");
        }
        self.frames += 1;
        let (events, time) = (click(&self.panel, id), frame_time(self.frames));
        let live = &mut self.live;
        self.panel.frame(live, &events, VIEWPORT, || time).asks
    }

    /// A frame without events, so that the tree shows what the last call changed.
    fn text(&mut self) -> String {
        self.frames += 1;
        let time = frame_time(self.frames);
        self.panel.frame(&mut self.live, &[], VIEWPORT, || time);
        self.panel.tree().describe()
    }

    /// What the window does for `Ask::Apply`.
    fn write(&mut self) -> bool {
        let text = self.panel.file_text(&self.files.config_text()).unwrap();
        self.files.write("config.json", &text);
        let file: Value = serde_json::from_str(&text).unwrap();
        self.panel.applied(Ok(&file))
    }

    fn unapplied(&self) -> usize {
        self.panel.history().unapplied().len()
    }
}

#[test]
fn apply_writes_only_the_edited_value_and_done_closes_after_it() {
    let mut window = Window::new();
    window.click(stepper(JUMPS)[1]);
    assert_eq!(window.click(APPLY), [Ask::Apply]);
    assert!(!window.write(), "Apply does not close");
    assert_eq!(
        window.files.config_text(),
        "[31457,\n 4, false,  \"slow\"]\n"
    );
    assert_eq!(window.click(APPLY), [], "nothing left to apply");

    window.click(control(GHOST));
    assert_eq!(window.click(DONE), [Ask::Apply]);
    assert!(!window.panel.applied(Err("the disk is full".into())));
    assert!(window.text().contains("Not applied: the disk is full"));
    assert_eq!(window.unapplied(), 1);
    assert_eq!(window.click(DONE), [Ask::Apply]);
    assert!(window.write(), "now it closes");
    assert_eq!(window.click(DONE), [Ask::Close], "nothing to apply");
}

#[test]
fn leaving_with_unapplied_edits_asks_first() {
    let mut window = Window::new();
    assert!(window.panel.leave(&mut window.live), "nothing to ask");
    window.click(stepper(JUMPS)[1]);
    window.click(APPLY);
    window.write();
    window.click(option(MODE, 1));

    assert!(!window.panel.leave(&mut window.live));
    let text = window.text();
    assert!(text.contains("Mode: slow to fast"), "{text}");
    assert!(!text.contains("Jumps"), "that one is applied");
    assert_eq!(window.click(CANCEL), [Ask::Stay]);
    assert!(window.panel.tree().get(control(GHOST)).is_some());

    assert!(!window.panel.leave(&mut window.live));
    window.text();
    assert_eq!(window.click(DISCARD), [Ask::Close]);
    assert_eq!(window.live.config(), &json!([31457, 4, false, "slow"]));

    window.panel = window.files.open(&window.live);
    window.click(control(GHOST));
    window.panel.leave(&mut window.live);
    window.text();
    assert_eq!(window.click(DONE), [Ask::Apply]);
    assert!(window.write());
}

/// Rule 9: a loaded save keeps its own config, whatever the answer.
#[test]
fn after_a_loaded_save_the_answer_does_not_reach_the_game() {
    for answer in [DISCARD, DONE] {
        let mut window = Window::new();
        window.click(option(MODE, 1));
        let saved = json!([9, 1, true, "slow"]);
        let loaded = window.live.edit_config(saved.clone()).unwrap();
        assert_eq!(loaded, LiveEdit::Retuned);
        assert!(!window.panel.save_loaded());
        window.text();
        assert!(window.panel.tree().get(CANCEL).is_none());
        let asks = window.click(answer);
        let apply = answer == DONE;
        assert_eq!(asks, [if apply { Ask::Apply } else { Ask::Close }]);
        assert!(!apply || window.write());
        assert_eq!(window.live.config(), &saved);
        assert_eq!(window.files.config_text().contains("fast"), apply);
    }
    let mut window = Window::new();
    assert!(window.panel.save_loaded(), "nothing to ask");
}

#[test]
fn a_change_on_disk_is_taken_in_or_asked_about() {
    let mut window = Window::new();
    window.click(stepper(JUMPS)[1]);
    let file = json!([31457, 9, true, "slow"]);
    window
        .panel
        .file_changed(&mut window.live, Ok(file.clone()));
    assert_eq!(window.live.config(), &json!([31457, 4, true, "slow"]));
    assert!(
        window
            .text()
            .contains("/1 is now 9 in the config file, and 4 here.")
    );
    assert_eq!(window.click(APPLY), [], "answer first");
    window.click(answers(JUMPS)[0]);
    window.files.write("config.json", &file.to_string());
    assert_eq!(window.click(APPLY), [Ask::Apply]);
    window.write();
    assert_eq!(window.files.config_text(), "[31457,4,true,\"slow\"]");

    window.click(stepper(JUMPS)[1]);
    window
        .panel
        .file_changed(&mut window.live, Ok(file.clone()));
    window.text();
    window.click(answers(JUMPS)[1]);
    assert_eq!(window.live.config(), &file);
    assert_eq!(window.unapplied(), 0);
    window.click(UNDO);
    assert_eq!(window.live.config()[1], json!(5));
}

#[test]
fn a_bad_file_is_reported_and_the_live_config_stays() {
    let mut window = Window::new();
    let history = window.panel.history().clone();
    for (file, why) in [
        (Err("line 3: expected a comma".to_string()), "line 3"),
        (Ok(json!([31457, 7, false, "slow"])), "7 is unlucky"),
        (Ok(json!({"speed": 1})), "Config file not used"),
        (Ok(json!([31457, 3, false, "sideways"])), "not used"),
    ] {
        window.panel.file_changed(&mut window.live, file);
        assert_eq!(window.live.config(), &config());
        assert_eq!(window.panel.history(), &history);
        let text = window.text();
        assert!(text.contains(why), "{why} in {text}");
    }
    window.panel.file_changed(&mut window.live, Ok(config()));
    assert!(!window.text().contains("not used"));
}

/// Every message and question at once, at the extremes of rule 24a.
#[test]
fn the_questions_fit_at_every_width_and_text_size() {
    for (width, scale) in [(240, 100), (240, 200), (360, 125), (640, 200)] {
        let mut window = Window::new();
        let prefs = json!({"width": width, "text_scale": scale}).to_string();
        window.files.write("tools/prefs.json", &prefs);
        window.panel = window.files.open(&window.live);
        window.panel.take_keys(true);
        window.click(control(GHOST));
        let file = json!([31457, 3, 5, "slow"]);
        window.panel.file_changed(&mut window.live, Ok(file));
        for leaving in [false, true] {
            if leaving {
                window.panel.leave(&mut window.live);
            }
            window.text();
            let (layout, warnings) = window.panel.host().layout(window.panel.tree(), &VIEW);
            let font = |w: &ui::UiWarning| matches!(w, ui::UiWarning::FontSize { .. });
            assert!(
                warnings.iter().all(font),
                "{width} at {scale}: {warnings:?}"
            );
            let [_, _, _, room] = layout.rect(SCROLL).unwrap().to_px();
            assert!(room >= 200, "{width} at {scale}: {room}");
        }
    }
}
