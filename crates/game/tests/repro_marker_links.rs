//! BR-14, from a second security review: a hard-linked `no-bundle.txt` (which a symlink check cannot see) is
//! refused without quoting it, so a report folder inside an agent's root cannot echo a file from elsewhere.

use game::repro::{BugBundle, NO_BUNDLE_FILE};
use std::path::PathBuf;

#[test]
fn a_hard_linked_marker_is_refused_without_quoting_its_contents() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("repro_marker_hard_link");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let secret = folder.join("secret.txt");
    std::fs::write(&secret, "TOP SECRET\n").unwrap();
    std::fs::hard_link(&secret, folder.join(NO_BUNDLE_FILE)).unwrap();
    let refused = BugBundle::file_in(&folder).unwrap_err().to_string();
    assert!(!refused.contains("TOP SECRET"), "{refused}");
    assert!(refused.contains("no bundle"), "{refused}");
    std::fs::remove_dir_all(&folder).unwrap();
}
