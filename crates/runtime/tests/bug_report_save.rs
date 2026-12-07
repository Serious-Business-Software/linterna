//! F9 in the window calls `bug_report::save`: it draws the state offscreen for the screenshot and writes the
//! report, still writing one when there is no GPU for the screenshot (F-95).

use game::Inputs;
use game::session::Session;
use pong::Pong;
use runtime::bug_report::{DEFAULT_DIR, SCREENSHOT_SIZE, save};

#[test]
fn saving_writes_a_replayable_report() {
    let config = serde_json::from_str(include_str!("../../pong/pong.json")).unwrap();
    let mut session = Session::<Pong>::from_json(config, 5, 60).unwrap();
    for _ in 0..30 {
        session.step(&Inputs::default());
    }
    let dir = std::env::temp_dir().join(format!("linterna-bug-save-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let folder = save(&session, &dir).unwrap();
    assert_eq!(folder, dir.join("pong-t30"));
    assert!(folder.join("replay.json").exists());
    if folder.join("screenshot.png").exists() {
        let bytes = std::fs::read(folder.join("screenshot.png")).unwrap();
        assert_eq!(&bytes[1..4], b"PNG");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn reports_go_to_bug_reports_at_720p_by_default() {
    assert_eq!(DEFAULT_DIR, "bug-reports");
    assert_eq!(SCREENSHOT_SIZE, [1280, 720]);
}
