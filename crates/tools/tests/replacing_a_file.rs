//! The one write of the config file (contract rules 9 and 10): whole or not at all.

mod shelf_rig;

use shelf_rig::Dir;
use tools::replace;

#[test]
fn the_file_is_replaced_whole() {
    let dir = Dir::new();
    dir.write("config.json", "old");
    let path = dir.path("config.json");
    let stamp = replace(&path, "old", "new").unwrap();
    assert_eq!(dir.text("config.json"), "new");
    assert_eq!(stamp, path.metadata().unwrap().modified().unwrap());
    assert_eq!(dir.names(""), ["config.json"], "no temporary file stays");
}

#[test]
fn a_file_changed_since_it_was_read_stays() {
    let dir = Dir::new();
    dir.write("config.json", "newer");
    let error = replace(&dir.path("config.json"), "old", "new").unwrap_err();
    assert!(error.to_string().contains("changed"), "{error}");
    assert_eq!(dir.text("config.json"), "newer");
    assert_eq!(dir.names(""), ["config.json"]);
    assert!(replace(&dir.path("gone.json"), "old", "new").is_err());
    assert_eq!(dir.names(""), ["config.json"]);
}

#[cfg(unix)]
#[test]
fn a_file_that_may_not_be_written_stays() {
    use std::fs::{Permissions, set_permissions};
    use std::os::unix::fs::PermissionsExt;
    let dir = Dir::new();
    dir.write("game/config.json", "old");
    let (folder, path) = (dir.path("game"), dir.path("game/config.json"));
    let mode = |path, mode| set_permissions(path, Permissions::from_mode(mode)).unwrap();
    // A rename could put another file in the place of a read-only one.
    mode(&path, 0o444);
    assert!(replace(&path, "old", "new").is_err());
    mode(&path, 0o644);
    mode(&folder, 0o555);
    // Root may write in any folder.
    let may = std::fs::write(folder.join("probe"), "").is_ok();
    let written = replace(&path, "old", "new");
    mode(&folder, 0o755);
    assert_eq!(written.is_ok(), may);
    assert_eq!(
        dir.text("game/config.json"),
        if may { "new" } else { "old" }
    );
}

#[cfg(unix)]
#[test]
fn a_linked_file_stays_a_link_and_keeps_its_mode() {
    use std::os::unix::fs::PermissionsExt;
    let dir = Dir::new();
    dir.write("shared/config.json", "old");
    let (real, link) = (dir.path("shared/config.json"), dir.path("config.json"));
    std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o600)).unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();
    replace(&link, "old", "new").unwrap();
    assert!(link.symlink_metadata().unwrap().is_symlink());
    assert_eq!(dir.text("shared/config.json"), "new");
    assert_eq!(real.metadata().unwrap().permissions().mode() & 0o777, 0o600);
}
