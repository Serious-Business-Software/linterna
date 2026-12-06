use std::ffi::OsStr;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use xtask::gate::dep_cache::{BUILDER, Cache, from_value, key, targets};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "gate-dep-seed-{}-{nanos}-{}",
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
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn cache(root: &Path, lock: &str) -> PathBuf {
    let dir = root.join(format!("deps-{}", key(lock, "rustc 1")));
    write(&dir.join("Cargo.lock"), lock);
    write(&dir.join("rustc-version"), "rustc 1");
    write(&dir.join("builder"), BUILDER);
    write(&dir.join("target/debug/deps/libdep.rlib"), "artifact");
    write(&dir.join("target/debug/build/tool/run"), "#!/bin/sh\n");
    std::fs::set_permissions(
        dir.join("target/debug/build/tool/run"),
        std::fs::Permissions::from_mode(0o555),
    )
    .unwrap();
    write(&dir.join("READY"), "ready\n");
    dir
}

#[test]
fn the_modal_app_uses_the_same_key_as_the_rust_side() {
    assert_eq!(key("judge lock\n", "rustc 1"), "bbd1b68295bb931c");
}

#[test]
fn a_cache_only_serves_the_lock_it_was_built_from() {
    let scratch = Scratch::new();
    let dir = cache(&scratch.0, "judge lock\n");
    let cache = Cache::open(&dir, None).unwrap();
    assert!(cache.matches_lock("judge lock\n"));
    assert!(!cache.matches_lock("candidate lock\n"));
}

#[test]
fn the_environment_is_optional_but_a_named_cache_must_validate() {
    assert!(from_value(None, None).unwrap().is_none());
    let scratch = Scratch::new();
    let dir = cache(&scratch.0, "judge lock\n");
    let opened = from_value(Some(dir.as_os_str()), None).unwrap().unwrap();
    assert!(opened.matches_lock("judge lock\n"));
    let missing = scratch.0.join("deps-0000000000000000");
    assert!(from_value(Some(OsStr::new(&missing)), None).is_err());
}

#[test]
fn seeding_clears_the_target_and_copies_the_cache_update() {
    let scratch = Scratch::new();
    let dir = cache(&scratch.0, "judge lock\n");
    let cache = Cache::open(&dir, None).unwrap();
    let target = scratch.0.join("worktree/target");
    write(&target.join("stale/old.txt"), "old");
    cache.seed(&target, None).unwrap();
    assert!(!target.join("stale/old.txt").exists());
    assert_eq!(
        std::fs::read_to_string(target.join("debug/deps/libdep.rlib")).unwrap(),
        "artifact"
    );
    let mode = std::fs::metadata(target.join("debug/build/tool/run"))
        .unwrap()
        .permissions()
        .mode();
    assert_ne!(mode & 0o100, 0, "an executable stayed executable");
    assert_eq!(
        std::fs::read_to_string(dir.join("target/debug/deps/libdep.rlib")).unwrap(),
        "artifact",
        "the cache itself changed"
    );
}

#[test]
fn a_symlinked_target_is_refused_and_left_alone() {
    let scratch = Scratch::new();
    let dir = cache(&scratch.0, "judge lock\n");
    let cache = Cache::open(&dir, None).unwrap();
    let elsewhere = scratch.0.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let target = scratch.0.join("worktree/target");
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &target).unwrap();
    let error = cache.seed(&target, None).unwrap_err();
    assert!(error.contains("symlink"), "{error}");
    assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0);
}

#[test]
fn the_concurrent_stage_seeds_every_target_before_it_starts() {
    let root = Path::new("/work/repo");
    let (parent, candidate) = (root.join("parent"), root.join("candidate"));
    let sequential = targets(&parent, &candidate, false);
    assert_eq!(
        sequential,
        vec![parent.join("target"), candidate.join("target")]
    );
    let parallel = targets(&parent, &candidate, true);
    for path in [
        parent.join("target"),
        candidate.join("target"),
        candidate.join("target/static"),
        parent.join("target/red_green"),
        candidate.join("target/red_green"),
    ] {
        assert!(
            parallel.contains(&path),
            "{path:?} missing from {parallel:?}"
        );
    }
}
