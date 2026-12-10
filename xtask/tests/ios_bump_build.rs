//! `cargo xtask ios <game> --bump-build` raises `ios_build` under `[package.metadata.linterna]` in the game's
//! manifest by one (Q3-2), adding it when it is missing, and leaves the rest of the manifest as it was.

use std::path::PathBuf;
use xtask::ios::{IosVersion, bump_build};

/// A throwaway workspace holding one package, `tg`, with this manifest text after its `[package]` table.
fn workspace(tag: &str, rest: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("xtask-bump-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/main.rs"), "fn main() {}\n").unwrap();
    let manifest = format!(
        "[package]\nname = \"tg\"\nversion = \"1.4.0\"\nedition = \"2021\"\n{rest}\n[workspace]\n"
    );
    std::fs::write(dir.join("Cargo.toml"), manifest).unwrap();
    dir
}

fn manifest(dir: &std::path::Path) -> String {
    std::fs::read_to_string(dir.join("Cargo.toml")).unwrap()
}

#[test]
fn a_set_build_number_goes_up_by_one_each_time() {
    let dir = workspace(
        "set",
        "\n[package.metadata.linterna]\norientation = \"portrait\"\nios_build = 41\n\n[dependencies]\n",
    );
    assert_eq!(bump_build(&dir, "tg").unwrap(), 42);
    assert_eq!(bump_build(&dir, "tg").unwrap(), 43);
    let text = manifest(&dir);
    assert!(
        text.contains("orientation = \"portrait\"\nios_build = 43\n"),
        "{text}"
    );
    assert!(text.contains("\n[dependencies]\n"), "{text}");
    assert_eq!(
        IosVersion::of_package(&dir, "tg").unwrap(),
        IosVersion {
            marketing: "1.4.0".into(),
            build: 43
        }
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_missing_build_number_starts_from_one() {
    let dir = workspace(
        "section",
        "\n[package.metadata.linterna]\norientation = \"portrait\"\n",
    );
    assert_eq!(IosVersion::of_package(&dir, "tg").unwrap().build, 1);
    assert_eq!(bump_build(&dir, "tg").unwrap(), 2);
    assert_eq!(IosVersion::of_package(&dir, "tg").unwrap().build, 2);
    assert!(manifest(&dir).contains("orientation = \"portrait\""));
    let _ = std::fs::remove_dir_all(&dir);

    let dir = workspace("bare", "");
    assert_eq!(bump_build(&dir, "tg").unwrap(), 2);
    assert_eq!(IosVersion::of_package(&dir, "tg").unwrap().build, 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_unreadable_build_number_is_refused_and_left_alone() {
    let rest = "\n[package.metadata.linterna]\nios_build = \"seven\"\n";
    let dir = workspace("bad", rest);
    let before = manifest(&dir);
    let error = bump_build(&dir, "tg").unwrap_err().to_string();
    assert!(error.contains("ios_build"), "{error}");
    assert_eq!(manifest(&dir), before);
    assert!(bump_build(&dir, "missing").is_err());
    let _ = std::fs::remove_dir_all(&dir);
}
