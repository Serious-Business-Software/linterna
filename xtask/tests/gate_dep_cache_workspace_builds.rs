//! A dependency cache that still holds a build of a workspace package is refused (F-81).

use std::path::{Path, PathBuf};
use xtask::gate::dep_cache::{BUILDER, Cache, key, workspace_builds, workspace_packages};

const LOCK: &str = "version = 4\n\n[[package]]\nname = \"fixed\"\nversion = \"0.1.0\"\n\n[[package]]\nname = \"serde\"\nversion = \"1.0.0\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\n\n[[package]]\nname = \"my-game\"\nversion = \"0.1.0\"\ndependencies = [\n \"fixed\",\n]\n";

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(tag: &str) -> Scratch {
    let path = std::env::temp_dir().join(format!("gate-dep-ws-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    Scratch(path)
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn cache(root: &Path) -> PathBuf {
    let dir = root.join(format!("deps-{}", key(LOCK, "rustc 1")));
    write(&dir.join("Cargo.lock"), LOCK);
    write(&dir.join("rustc-version"), "rustc 1");
    write(&dir.join("builder"), BUILDER);
    write(&dir.join("READY"), "ready\n");
    write(
        &dir.join("target/debug/.fingerprint/serde-1a2b/lib-serde"),
        "x",
    );
    write(
        &dir.join("target/release/.fingerprint/serde-3c4d/lib-serde"),
        "x",
    );
    dir
}

#[test]
fn workspace_packages_are_the_lock_entries_without_a_source() {
    assert_eq!(workspace_packages(LOCK), ["fixed", "my-game"]);
}

#[test]
fn only_third_party_builds_are_allowed_in_a_cache() {
    let s = scratch("clean");
    let dir = cache(&s.0);
    assert!(workspace_builds(&dir.join("target"), LOCK).is_empty());
    assert!(Cache::open(&dir, None).is_ok());
}

#[test]
fn a_release_workspace_build_left_by_clean_workspace_is_refused() {
    let s = scratch("release");
    let dir = cache(&s.0);
    write(
        &dir.join("target/release/.fingerprint/fixed-9e8f/lib-fixed"),
        "x",
    );
    write(
        &dir.join("target/x86_64-unknown-linux-gnu/release/.fingerprint/my-game-77aa/lib-my_game"),
        "x",
    );
    assert_eq!(
        workspace_builds(&dir.join("target"), LOCK),
        [
            "release/.fingerprint/fixed-9e8f",
            "x86_64-unknown-linux-gnu/release/.fingerprint/my-game-77aa"
        ]
    );
    let error = Cache::open(&dir, None).err().unwrap();
    assert!(error.contains("workspace builds"), "{error}");
}
