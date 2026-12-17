//! BR-13, from a security review: `BugBundle::file_in` never follows a `no-bundle.txt` symlink or quotes more than
//! a short first line of the marker, so a report folder inside an agent's root cannot make it echo a file from
//! outside the root.

use game::repro::{BugBundle, NO_BUNDLE_FILE};
use std::path::PathBuf;

fn folder(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

#[test]
fn a_symlinked_marker_is_refused_without_quoting_its_target() {
    let folder = folder("repro_marker_symlink");
    let secret = folder.join("secret.txt");
    std::fs::write(&secret, "TOP SECRET\n").unwrap();
    std::os::unix::fs::symlink(&secret, folder.join(NO_BUNDLE_FILE)).unwrap();
    let refused = BugBundle::file_in(&folder).unwrap_err().to_string();
    assert!(!refused.contains("TOP SECRET"), "{refused}");
    assert!(refused.contains("no bundle"), "{refused}");
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn only_a_short_first_line_of_the_marker_is_quoted() {
    let folder = folder("repro_marker_long");
    let text = format!("{}\nSECOND LINE\n", "x".repeat(1000));
    std::fs::write(folder.join(NO_BUNDLE_FILE), text).unwrap();
    let refused = BugBundle::file_in(&folder).unwrap_err().to_string();
    assert!(!refused.contains("SECOND LINE"), "{refused}");
    assert!(!refused.contains(&"x".repeat(301)), "{refused}");
    std::fs::remove_dir_all(&folder).unwrap();
}
