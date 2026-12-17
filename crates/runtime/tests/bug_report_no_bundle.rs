//! BR-12: F9 on an edited session marks its report folder as having no bundle, so `repro` refuses the folder with
//! the reason instead of reading its replay as an older report.

use game::Inputs;
use game::repro::{BugBundle, NO_BUNDLE_FILE};
use game::session::Session;
use pong::Pong;
use runtime::bug_report::write;

#[test]
fn an_edited_session_report_is_marked_and_refused() {
    let dir = std::env::temp_dir().join(format!("linterna-bug-no-bundle-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = serde_json::from_str(include_str!("../../pong/pong.json")).unwrap();
    let mut run = Session::<Pong>::from_json(config, 5, 60).unwrap();
    run.with_state(|_| ());
    for _ in 0..12 {
        run.step(&Inputs::default());
    }
    let folder = write(&run, &dir, None).unwrap();
    let marker = std::fs::read_to_string(folder.join(NO_BUNDLE_FILE)).unwrap();
    assert!(
        marker.contains("the state was edited at tick 0"),
        "{marker}"
    );
    let refused = BugBundle::file_in(&folder).unwrap_err().to_string();
    assert!(
        refused.contains("the state was edited at tick 0"),
        "{refused}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
