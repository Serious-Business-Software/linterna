//! The font manifest, `cargo xtask fonts`, and the committed default font staying in step with its inputs.

use std::path::{Path, PathBuf};
use xtask::fonts::{load_manifest, stale, write_all};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// A throwaway repository holding only the font inputs, so writing outputs never touches the real tree.
fn temp_repo(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("linterna-fonts-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("assets/fonts")).unwrap();
    for name in ["fonts.json", "AtkinsonHyperlegible-Regular.ttf"] {
        let from = repo().join("assets/fonts").join(name);
        std::fs::copy(from, dir.join("assets/fonts").join(name)).unwrap();
    }
    dir
}

#[test]
fn the_manifest_declares_the_default_font() {
    let entries = load_manifest(&repo()).unwrap();
    let default = entries.iter().find(|e| e.name == "default").unwrap();
    assert_eq!(default.sizes, [12, 16, 20, 24, 32, 40, 48, 64]);
    assert_eq!(default.replacement, '?');
    assert_eq!(default.chars, None);
    assert_eq!(
        default.ttf,
        Path::new("assets/fonts/AtkinsonHyperlegible-Regular.ttf")
    );
    assert_eq!(default.out, Path::new("crates/game/fonts/default"));
}

#[test]
fn committed_default_font_matches_a_fresh_pack() {
    let repo = repo();
    assert!(repo.join("crates/game/fonts/default.png").is_file());
    assert!(repo.join("crates/game/fonts/default.json").is_file());
    let stale = stale(&repo).unwrap();
    assert!(
        stale.is_empty(),
        "stale font outputs {stale:?}: run `cargo xtask fonts`"
    );
}

#[test]
fn a_changed_or_missing_output_is_reported_stale() {
    let dir = temp_repo("stale");
    assert_eq!(stale(&dir).unwrap().len(), 2, "nothing written yet");
    let written = write_all(&dir).unwrap();
    assert_eq!(written.len(), 2);
    assert!(stale(&dir).unwrap().is_empty());

    let png = dir.join("crates/game/fonts/default.png");
    let mut bytes = std::fs::read(&png).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    std::fs::write(&png, bytes).unwrap();
    std::fs::remove_file(dir.join("crates/game/fonts/default.json")).unwrap();
    let mut found = stale(&dir).unwrap();
    found.sort();
    assert_eq!(
        found,
        [
            PathBuf::from("crates/game/fonts/default.json"),
            PathBuf::from("crates/game/fonts/default.png"),
        ]
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_unknown_manifest_field_is_an_error() {
    let dir = temp_repo("unknown");
    let path = dir.join("assets/fonts/fonts.json");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replacen("\"sizes\"", "\"size\"", 1)).unwrap();
    assert!(load_manifest(&dir).is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}
