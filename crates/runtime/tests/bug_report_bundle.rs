//! A bug report folder also holds `bundle.json` (BR-4), which reproduces the run bit for bit, and its README says
//! how to turn it into a failing test.

use game::Inputs;
use game::repro::{BUNDLE_FILE, BugBundle, Reproduction, reproduce};
use game::session::Session;
use pong::Pong;
use runtime::bug_report::write;

#[test]
fn a_report_holds_a_bundle_that_reproduces() {
    let dir = std::env::temp_dir().join(format!("linterna-bug-bundle-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = serde_json::from_str(include_str!("../../pong/pong.json")).unwrap();
    let mut run = Session::<Pong>::from_json(config, 5, 60).unwrap();
    let mut up = Inputs::default();
    up.players[0].axis = [0, 1];
    for _ in 0..40 {
        run.step(&up);
    }
    let folder = write(&run, &dir, None).unwrap();
    let text = std::fs::read_to_string(folder.join(BUNDLE_FILE)).unwrap();
    let bundle = BugBundle::from_json(&text).unwrap();
    assert_eq!(bundle, BugBundle::of(&run, None).unwrap());
    assert_eq!(bundle.tick, 40);
    assert_eq!(bundle.hash, run.hash().to_hex());
    let Reproduction::Reproduced(again) = reproduce::<Pong>(&bundle).unwrap() else {
        panic!("the report did not reproduce");
    };
    assert_eq!(again.hash(), run.hash());
    let readme = std::fs::read_to_string(folder.join("README.txt")).unwrap();
    assert!(readme.contains("cargo xtask repro"), "{readme}");
    std::fs::remove_dir_all(&dir).unwrap();
}
