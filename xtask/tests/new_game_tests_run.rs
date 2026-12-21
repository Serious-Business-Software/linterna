//! A game made by `cargo xtask new` has tests its own manifest finds, and they pass (the starter's manifest names a
//! merged test harness that the generator does not copy, so `cargo test -p <name>` failed on a fresh game).

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use xtask::new_game::create;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

/// A fresh empty directory per call, so tests running in parallel never share one.
fn scratch(tag: &str) -> PathBuf {
    static CALLS: AtomicU32 = AtomicU32::new(0);
    let n = CALLS.fetch_add(1, Ordering::SeqCst);
    let dir =
        std::env::temp_dir().join(format!("linterna-newrun-{tag}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_standalone_game_manifest_finds_its_test_file() {
    let root = scratch("meta");
    let out = root.join("coin_rush");
    create(&repo(), "coin_rush", Some(&out)).unwrap();
    let meta = Command::new(env!("CARGO"))
        .args([
            "metadata",
            "--no-deps",
            "--offline",
            "--format-version",
            "1",
        ])
        .arg("--manifest-path")
        .arg(out.join("Cargo.toml"))
        .output()
        .unwrap();
    assert!(
        meta.status.success(),
        "{}",
        String::from_utf8_lossy(&meta.stderr)
    );
    let json: Value = serde_json::from_slice(&meta.stdout).unwrap();
    let tests: Vec<String> = json["packages"][0]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["kind"][0] == "test")
        .map(|t| t["src_path"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(tests.len(), 1, "{tests:?}");
    assert!(tests[0].ends_with("tests/coin_rush.rs"), "{tests:?}");
    assert!(Path::new(&tests[0]).exists(), "{tests:?}");
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_game_made_in_the_workspace_leaves_test_discovery_automatic() {
    let fake = scratch("inside");
    for rel in [
        "Cargo.toml",
        "starter.json",
        "src/lib.rs",
        "src/main.rs",
        "tests/starter.rs",
    ] {
        let to = fake.join("crates/starter").join(rel);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(repo().join("crates/starter").join(rel), to).unwrap();
    }
    std::fs::create_dir_all(fake.join("crates/linterna")).unwrap();
    let made = create(&fake, "rocks", None).unwrap();
    let manifest = std::fs::read_to_string(made.join("Cargo.toml")).unwrap();
    assert!(!manifest.contains("autotests"), "{manifest}");
    assert!(!manifest.contains("[[test]]"), "{manifest}");
    assert!(made.join("tests/rocks.rs").exists());
    std::fs::remove_dir_all(&fake).unwrap();
}

#[test]
fn a_standalone_game_runs_its_tests_and_they_pass() {
    let root = scratch("run");
    let out = root.join("coin_rush");
    create(&repo(), "coin_rush", Some(&out)).unwrap();
    // The workspace lockfile pins every dependency, so the build needs no index lookups.
    std::fs::copy(repo().join("Cargo.lock"), out.join("Cargo.lock")).unwrap();
    let run = Command::new(env!("CARGO"))
        .args(["test", "--offline", "--no-default-features"])
        .arg("--manifest-path")
        .arg(out.join("Cargo.toml"))
        .env("CARGO_TARGET_DIR", root.join("target"))
        .env("LINTERNA_NO_DEVICES", "1")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&run.stdout);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(run.status.success(), "{stdout}\n{stderr}");
    assert!(stdout.contains("test result: ok. 4 passed"), "{stdout}");
    std::fs::remove_dir_all(&root).unwrap();
}
