//! Apply as the window does it (contract rules 9, 10 and 12): checked by the game, written once, and never half.

mod tool_panel_rig;

use runtime::config::ConfigWatch;
use runtime::tool_panel::{DONE, option};
use serde_json::{Value, json};
use tool_panel_rig::{Files, Live, MODE, Panel, VIEWPORT, click, config, frame_time, live};

/// Not as the engine would write it, so that any other change shows.
const TEXT: &str = "[31457,\n 3, false,  \"slow\"]\n";

struct Window {
    files: Files,
    live: Live<true>,
    panel: Panel<true>,
    watch: ConfigWatch,
    frames: u64,
}

impl Window {
    fn new() -> Window {
        let (files, live) = (Files::new(), live());
        files.write("config.json", TEXT);
        let (panel, watch) = (files.open(&live), files.watch());
        Window {
            files,
            live,
            panel,
            watch,
            frames: 0,
        }
    }

    /// Sets the mode to fast, which no test below does on disk but one.
    fn edit(&mut self) {
        self.frames += 1;
        let (events, time) = (click(&self.panel, option(MODE, 1)), frame_time(self.frames));
        let live = &mut self.live;
        self.panel.frame(live, &events, VIEWPORT, || time);
        assert_eq!(self.panel.history().unapplied().len(), 1);
    }

    fn apply(&mut self) -> bool {
        self.panel.write_file(&mut self.live, &mut self.watch)
    }

    /// Everything the panel shows, with what the last call changed.
    fn text(&mut self) -> String {
        self.frames += 1;
        let time = frame_time(self.frames);
        let live = &mut self.live;
        self.panel.frame(live, &[], VIEWPORT, || time);
        format!("{:?}", self.panel.tree())
    }

    /// Writes `text` with a time of its own, which a coarse clock could give two writes alike.
    fn disk(&self, text: &str, after: u64) {
        self.files.write("config.json", text);
        let path = self.files.0.join("config.json");
        let file = std::fs::File::options().write(true).open(path).unwrap();
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(after);
        file.set_modified(later).unwrap();
    }
}

#[test]
fn apply_writes_the_edit_and_the_watch_sees_nothing_new() {
    let mut window = Window::new();
    window.edit();
    assert!(!window.apply(), "it stays open");
    assert_eq!(window.files.config_text(), TEXT.replace("slow", "fast"));
    assert!(window.panel.history().unapplied().is_empty());
    assert!(window.watch.changed_text().is_none());
    // Nor does the watch restart a game that went on from a save of its own meanwhile.
    let other = json!([1, 1, true, "slow"]);
    let watch = &mut window.watch;
    assert!(
        watch
            .poll_new_config::<tool_panel_rig::Bench<true>>(&other)
            .is_none()
    );
    // What someone else writes is still seen.
    window.disk(TEXT, 5);
    assert_eq!(window.watch.changed_text(), Some(Ok(TEXT.to_string())));
}

#[test]
fn a_config_the_game_refuses_is_not_written() {
    let mut window = Window::new();
    let only = json!({"title": "Mode", "game": "bench", "blocks": [
        {"choice": "/3", "options": ["slow", "fast"]}]});
    let tool = tools::Tool::parse(&only.to_string()).unwrap();
    window.panel = window.files.open_tool(tool, &window.live).unwrap();
    window.frames += 1;
    let (events, time) = (
        click(&window.panel, option(0, 1)),
        frame_time(window.frames),
    );
    window
        .panel
        .frame(&mut window.live, &events, VIEWPORT, || time);
    // 7 is a count the game refuses, at a pointer this tool does not name.
    let bad = TEXT.replace('3', "7").replace("71457", "31457");
    window.disk(&bad, 5);
    assert!(!window.apply());
    assert_eq!(window.files.config_text(), bad);
    assert_eq!(window.panel.history().unapplied().len(), 1);
    assert!(window.text().contains("unlucky"));
}

#[test]
fn a_change_the_panel_has_not_seen_is_taken_in_first() {
    let mut window = Window::new();
    window.edit();
    let theirs = TEXT.replace('3', "4").replace("41457", "31457");
    window.disk(&theirs, 5);
    assert!(!window.apply());
    assert_eq!(window.files.config_text(), theirs.replace("slow", "fast"));
    assert_eq!(window.live.config()[1], 4);

    // Where both changed the same value nothing is written until that is answered.
    let mut window = Window::new();
    window.edit();
    let theirs = TEXT.replace("\"slow\"", "\"fast\" ");
    window.disk(&theirs, 5);
    window.apply();
    // They agree here, so there is nothing to ask. With a third value there would be.
    assert!(window.panel.history().conflicts().is_empty());

    let mut window = Window::new();
    window.click_number();
    let theirs = TEXT.replace(" 3,", " 9,");
    window.disk(&theirs, 5);
    assert!(!window.apply());
    assert_eq!(window.files.config_text(), theirs);
    assert_eq!(window.panel.history().conflicts().len(), 1);
    assert_eq!(window.panel.history().unapplied().len(), 1);
}

impl Window {
    /// Steps the count of jumps up by one.
    fn click_number(&mut self) {
        let up = runtime::tool_panel::stepper(tool_panel_rig::JUMPS)[1];
        self.frames += 1;
        let (events, time) = (click(&self.panel, up), frame_time(self.frames));
        let live = &mut self.live;
        self.panel.frame(live, &events, VIEWPORT, || time);
    }
}

#[cfg(unix)]
#[test]
fn a_folder_that_may_not_be_written_leaves_the_edits_unapplied() {
    use std::fs::{Permissions, set_permissions};
    use std::os::unix::fs::PermissionsExt;
    let mut window = Window::new();
    window.edit();
    let dir = window.files.0.clone();
    set_permissions(&dir, Permissions::from_mode(0o555)).unwrap();
    // Root may write in any folder.
    let may = std::fs::write(dir.join("probe"), "").is_ok();
    // Done does not close on edits that were not written.
    window.frames += 1;
    let (events, time) = (click(&window.panel, DONE), frame_time(window.frames));
    window
        .panel
        .frame(&mut window.live, &events, VIEWPORT, || time);
    let closed = window.apply();
    set_permissions(&dir, Permissions::from_mode(0o755)).unwrap();
    assert_eq!(closed, may);
    if !may {
        assert_eq!(window.files.config_text(), TEXT);
        assert_eq!(window.panel.history().unapplied().len(), 1);
        assert!(window.text().contains("Not applied"));
    }
}

#[test]
fn done_closes_once_it_is_written_and_a_missing_file_is_an_error() {
    let mut window = Window::new();
    window.edit();
    std::fs::remove_file(window.files.0.join("config.json")).unwrap();
    assert!(!window.apply());
    assert_eq!(window.panel.history().unapplied().len(), 1);
    window.disk(TEXT, 5);
    window.frames += 1;
    let (events, time) = (click(&window.panel, DONE), frame_time(window.frames));
    let live = &mut window.live;
    let asks = window.panel.frame(live, &events, VIEWPORT, || time).asks;
    assert_eq!(asks.len(), 1);
    assert!(window.apply());
    let file: Value = serde_json::from_str(&window.files.config_text()).unwrap();
    let mut whole = config();
    whole[3] = json!("fast");
    assert_eq!(file, whole);
}
