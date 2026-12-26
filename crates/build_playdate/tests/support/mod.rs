//! A small game that uses `handheld`.

use builders::{GameInfo, conformance};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

/// An empty folder of its own for each call.
pub fn folder(name: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    let id = std::process::id();
    let dir = std::env::temp_dir().join(format!("build-playdate-{name}-{id}-{next}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    // Cargo names folders in full.
    fs::canonicalize(&dir).unwrap()
}

pub fn put(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// The game `coin_rush` in a repository with a `handheld` crate, and `settings` for its release.
pub fn game(settings: &str) -> GameInfo {
    let root = folder("game");
    conformance::sample_game(&root).unwrap();
    let head = |name: &str| {
        format!("[package]\nname = {name:?}\nversion = \"1.0.0\"\nedition = \"2024\"\n")
    };
    put(&root, "crates/handheld/Cargo.toml", &head("handheld"));
    put(&root, "crates/handheld/src/lib.rs", "#![no_std]\n");
    let uses = "[dependencies]\nhandheld = { path = \"../handheld\" }\n";
    let text = head("coin_rush") + uses + "[package.metadata.linterna]\n" + settings;
    put(&root, "crates/coin_rush/Cargo.toml", &text);
    let game = "#![no_std]\nconst ONE_BIT: Option<u8> = Some(1);\n";
    put(&root, "crates/coin_rush/src/lib.rs", game);
    let mut cargo = Command::new(env!("CARGO"));
    cargo
        .current_dir(&root)
        .args(["generate-lockfile", "--offline"]);
    assert!(cargo.output().unwrap().status.success());
    GameInfo::load(&root, "coin_rush").unwrap()
}
