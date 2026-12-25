//! OT-3, conformance test 7 (the F9 part): F9 on a session that went on from a live edit or a save writes the state
//! and the picture without a replay, and says why. Also when a tool may open at all (rule 17).

#[allow(dead_code)]
mod live_edit_game;

use game::repro::{BugBundle, NO_BUNDLE_FILE};
use live_edit_game::*;
use render::readback::RgbaImage;
use runtime::bug_report::{save, write_any};
use runtime::config::{Common, ConfigWatch};
use runtime::launch::NoTools;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

fn folder(test: &str) -> PathBuf {
    let name = format!("linterna-bug-resumed-{test}-{}", std::process::id());
    let dir = std::env::temp_dir().join(name);
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

/// A game retuned at tick 40 and played to tick 50.
fn edited() -> Live<true> {
    let mut live = plain::<true>([3, 0]);
    play(&mut live, 40, 0);
    live.edit_config(json!([4, 0])).unwrap();
    play(&mut live, 10, 0);
    live
}

#[test]
fn a_live_edited_game_gets_its_report_without_a_replay() {
    let dir = folder("edited");
    let live = edited();
    let image = RgbaImage {
        width: 2,
        height: 1,
        pixels: vec![255; 8],
    };
    let report = write_any(live.session(), &dir, Some(&image)).unwrap();
    assert_eq!(report, dir.join("walker-t50"));
    assert!(report.join("screenshot.png").exists());
    let state: Value = serde_json::from_str(&read(&report.join("state.json"))).unwrap();
    assert_eq!(state, live.session().state_json().unwrap());
    assert!(!report.join("replay.json").exists() && !report.join("bundle.json").exists());

    let readme = read(&report.join("README.txt"));
    assert!(readme.contains("at tick 50 (seed 77)"), "{readme}");
    assert!(
        readme.contains("No replay.json: a replay starts at tick 0"),
        "{readme}"
    );
    assert!(readme.contains("went on from tick 40"), "{readme}");
    assert!(!readme.contains("--replay"), "{readme}");
    assert!(read(&report.join(NO_BUNDLE_FILE)).contains("resumed at tick 40"));
    let refused = BugBundle::file_in(&report).unwrap_err().to_string();
    assert!(refused.contains("resumed at tick 40"), "{refused}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn f9_reports_a_resumed_game() {
    let dir = folder("f9");
    let report = save(edited().session(), &dir).unwrap();
    assert!(report.join("state.json").exists() && report.join("README.txt").exists());
    assert!(!report.join("replay.json").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_tool_needs_a_config_file_and_a_live_game() {
    let live = plain::<true>([3, 0]);
    let playback = Live::playback(session::<true>([3, 0], 2));
    let bare = ConfigWatch::new("[3, 0]", Common::default());
    let common = Common {
        config: Some(PathBuf::from("walker.json")),
        ..Common::default()
    };
    let file = ConfigWatch::new("[3, 0]", common);
    assert_eq!(live.no_tools(Some(&file)), None);
    assert_eq!(live.no_tools(None), Some(NoTools::NoConfigFile));
    assert_eq!(live.no_tools(Some(&bare)), Some(NoTools::NoConfigFile));
    assert_eq!(playback.no_tools(Some(&file)), Some(NoTools::Playback));
    assert!(NoTools::Playback.to_string().contains("recording"));
}
