//! Unique temporary workspace helpers for `build_atari2600` tests.

use builders::{GameInfo, conformance};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

pub fn folder(tag: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("build-atari2600-{tag}-{pid}-{n}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::canonicalize(&dir).unwrap()
}

pub fn put(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// Creates a lightweight sample `#![no_std]` Atari 2600 game repository for fast conformance and fit tests.
pub fn sample_no_std_game(settings: &str, no_std: bool) -> GameInfo {
    let root = folder("sample");
    conformance::sample_game(&root).unwrap();
    let head = |name: &str| {
        format!("[package]\nname = {name:?}\nversion = \"1.0.0\"\nedition = \"2024\"\n")
    };
    put(&root, "crates/atari2600/Cargo.toml", &head("atari2600"));
    put(&root, "crates/atari2600/src/lib.rs", "#![no_std]\n");
    let deps = "[dependencies]\natari2600 = { path = \"../atari2600\" }\n";
    let meta = format!("[package.metadata.linterna]\n{settings}\n");
    put(
        &root,
        "crates/coin_rush/Cargo.toml",
        &(head("coin_rush") + deps + &meta),
    );
    let src = if no_std {
        "#![no_std]\npub struct CoinRush;\n"
    } else {
        "pub struct CoinRush;\n"
    };
    put(&root, "crates/coin_rush/src/lib.rs", src);
    let status = Command::new(env!("CARGO"))
        .current_dir(&root)
        .args(["generate-lockfile", "--offline"])
        .output()
        .unwrap()
        .status;
    assert!(status.success());
    GameInfo::load(&root, "coin_rush").unwrap()
}
