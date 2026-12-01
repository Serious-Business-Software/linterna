use agent::{ErrorCode, FileRoot};
use std::path::PathBuf;

/// A scratch directory that is removed with everything in it when dropped, even if the test panics.
struct ScratchDir(PathBuf);

impl ScratchDir {
    fn new(name: &str) -> ScratchDir {
        let dir =
            std::env::temp_dir().join(format!("linterna-unread-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        ScratchDir(dir.canonicalize().unwrap())
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_path_through_a_file_is_refused() {
    let dir = ScratchDir::new("file");
    std::fs::write(dir.0.join("plain.txt"), "x").unwrap();
    let root = FileRoot::new(&dir.0).unwrap();
    let err = root.resolve("plain.txt/sub/out.json".as_ref()).unwrap_err();
    assert_eq!(err.code, ErrorCode::Path, "{err}");
    assert!(err.message.contains("plain.txt/sub/out.json"), "{err}");
}

#[test]
fn a_symlink_loop_is_refused() {
    let dir = ScratchDir::new("loop");
    std::os::unix::fs::symlink(dir.0.join("a"), dir.0.join("b")).unwrap();
    std::os::unix::fs::symlink(dir.0.join("b"), dir.0.join("a")).unwrap();
    let root = FileRoot::new(&dir.0).unwrap();
    let err = root.resolve("a/out.json".as_ref()).unwrap_err();
    assert_eq!(err.code, ErrorCode::Path, "{err}");
}

#[test]
fn a_missing_path_still_resolves() {
    let dir = ScratchDir::new("missing");
    let root = FileRoot::new(&dir.0).unwrap();
    let path = root.resolve("new/deeper/out.json".as_ref()).unwrap();
    assert_eq!(path, dir.0.join("new/deeper/out.json"));
}
