use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use xtask::gate::dep_cache::{BUILDER, Cache, key};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "gate-dep-cache-{}-{nanos}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&path).unwrap();
        Scratch(path)
    }
}

/// Tests run in parallel threads of one process and can read the same clock tick.
static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::process::Command::new("chmod")
            .arg("-R")
            .arg("u+w")
            .arg(&self.0)
            .status();
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write(path: &Path, text: &str, mode: u32) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    // Replace rather than overwrite: a read-only file cannot be rewritten by the unprivileged gate user.
    let _ = std::fs::remove_file(path);
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// A cache directory with the layout `Cache::open` expects, before the optional damage.
fn cache(root: &Path, lock: &str, rustc: &str) -> PathBuf {
    let dir = root.join(format!("deps-{}", key(lock, rustc)));
    write(&dir.join("Cargo.lock"), lock, 0o444);
    write(&dir.join("rustc-version"), rustc, 0o444);
    write(&dir.join("builder"), BUILDER, 0o444);
    write(&dir.join("target/deps/libdep.rlib"), "artifact", 0o444);
    write(&dir.join("READY"), "ready\n", 0o444);
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    std::fs::set_permissions(dir.join("target"), std::fs::Permissions::from_mode(0o555)).unwrap();
    std::fs::set_permissions(
        dir.join("target/deps"),
        std::fs::Permissions::from_mode(0o555),
    )
    .unwrap();
    dir
}

#[test]
fn the_key_covers_the_judge_lock_the_toolchain_and_the_builder() {
    let a = key("lock a\n", "rustc 1");
    assert_eq!(a, key("lock a\n", "rustc 1"));
    assert_ne!(a, key("lock b\n", "rustc 1"));
    assert_ne!(a, key("lock a\n", "rustc 2"));
    assert_eq!(a.len(), 16);
    assert!(a.bytes().all(|b| b.is_ascii_hexdigit()));
}

#[test]
fn a_matching_cache_is_read_and_reports_the_judge_lock() {
    let scratch = Scratch::new();
    let dir = cache(&scratch.0, "lock\n", "rustc 1.95.0\n");
    let opened = Cache::open(&dir, Some((12345, 12345))).unwrap();
    assert_eq!(opened.lock_text(), "lock\n");
}

#[test]
fn a_directory_named_for_another_lock_or_toolchain_is_refused() {
    let scratch = Scratch::new();
    let dir = cache(&scratch.0, "lock\n", "rustc 1\n");
    let other = scratch.0.join("deps-0000000000000000");
    std::fs::rename(&dir, &other).unwrap();
    assert!(Cache::open(&other, None).is_err());
    let changed = scratch
        .0
        .join(format!("deps-{}", key("other\n", "rustc 1")));
    std::fs::rename(&other, &changed).unwrap();
    assert!(Cache::open(&changed, None).is_err());
}

#[test]
fn symlinks_inside_the_cache_are_refused() {
    let scratch = Scratch::new();
    let dir = cache(&scratch.0, "lock\n", "rustc 1\n");
    std::fs::set_permissions(dir.join("target"), std::fs::Permissions::from_mode(0o755)).unwrap();
    std::os::unix::fs::symlink("deps/libdep.rlib", dir.join("target/planted")).unwrap();
    std::fs::set_permissions(dir.join("target"), std::fs::Permissions::from_mode(0o555)).unwrap();
    assert!(Cache::open(&dir, None).is_err());
}

#[test]
fn a_cache_the_gate_user_could_write_is_refused() {
    let scratch = Scratch::new();
    let dir = cache(&scratch.0, "lock\n", "rustc 1\n");
    std::fs::set_permissions(
        dir.join("target/deps/libdep.rlib"),
        std::fs::Permissions::from_mode(0o666),
    )
    .unwrap();
    let error = Cache::open(&dir, Some((12345, 12345))).unwrap_err();
    assert!(error.contains("writable"), "{error}");
}

#[test]
fn missing_or_mismatched_markers_are_refused() {
    let scratch = Scratch::new();
    let dir = cache(&scratch.0, "lock\n", "rustc 1\n");
    // The cache directory is read-only; reopen it (as its owner) to damage it.
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::remove_file(dir.join("READY")).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    assert!(Cache::open(&dir, None).is_err());

    let scratch = Scratch::new();
    let dir = cache(&scratch.0, "lock\n", "rustc 1\n");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    write(&dir.join("builder"), "another builder", 0o444);
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    assert!(Cache::open(&dir, None).is_err());
}
