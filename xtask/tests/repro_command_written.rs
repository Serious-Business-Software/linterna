//! BR-10: `cargo xtask repro` fails when the game's binary exits without writing a test (a binary that does not
//! play through `linterna::Play::run`, or one built without its window feature), instead of reporting success.

use std::path::PathBuf;
use xtask::repro::{test_files, wrote_one};

#[test]
fn only_generated_test_files_count_and_a_run_must_add_one() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("repro_command_written");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(test_files(&dir).is_empty());
    std::fs::create_dir_all(dir.join("data")).unwrap();
    std::fs::write(dir.join("dodge.rs"), "").unwrap();
    std::fs::write(dir.join("bug_dodge_t9.rs"), "").unwrap();
    std::fs::write(dir.join("data/bug_dodge_t9.json"), "").unwrap();
    let before = test_files(&dir);
    assert_eq!(before.iter().collect::<Vec<_>>(), ["bug_dodge_t9.rs"]);
    let err = wrote_one(&before, &dir, "dodge").unwrap_err().to_string();
    assert!(
        err.contains("wrote no test") && err.contains("dodge"),
        "{err}"
    );
    std::fs::write(dir.join("bug_dodge_t9_2.rs"), "").unwrap();
    assert_eq!(
        wrote_one(&before, &dir, "dodge").unwrap(),
        "bug_dodge_t9_2.rs"
    );
}
