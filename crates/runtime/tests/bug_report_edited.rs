//! BR-11: F9 on a session whose state was edited (a save loaded at tick 0, say) still writes the report, without
//! `bundle.json`, and its README says why there is none.

use game::Inputs;
use game::session::Session;
use pong::Pong;
use runtime::bug_report::write;

#[test]
fn an_edited_session_still_gets_its_report_without_a_bundle() {
    let dir = std::env::temp_dir().join(format!("linterna-bug-edited-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = serde_json::from_str(include_str!("../../pong/pong.json")).unwrap();
    let mut run = Session::<Pong>::from_json(config, 5, 60).unwrap();
    run.with_state(|_| ());
    for _ in 0..12 {
        run.step(&Inputs::default());
    }
    let folder = write(&run, &dir, None).unwrap();
    assert!(folder.join("replay.json").exists());
    assert!(!folder.join("bundle.json").exists());
    let readme = std::fs::read_to_string(folder.join("README.txt")).unwrap();
    assert!(
        readme.contains("No bundle.json: the state was edited at tick 0"),
        "{readme}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
