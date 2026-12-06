use std::path::Path;
use xtask::gate::lock_path;

#[test]
fn lock_file_is_keyed_by_the_main_repository_path() {
    let home = Path::new("/home/u");
    let a = lock_path(home, Path::new("/code/engine"));
    assert_eq!(a, lock_path(home, Path::new("/code/engine")));
    assert_ne!(a, lock_path(home, Path::new("/tmp/xtask-test-1")));
    let name = a.file_name().unwrap().to_string_lossy().into_owned();
    assert!(
        name.starts_with(".engine-gate-") && name.ends_with(".lock"),
        "{name}"
    );
    assert_eq!(a.parent(), Some(home));
    assert_eq!(name.len(), ".engine-gate-".len() + 12 + ".lock".len());
}
