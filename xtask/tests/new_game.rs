//! `cargo xtask new <name>` copies the starter game under a new name, inside the workspace or standalone (F-91).

use std::path::{Path, PathBuf};
use xtask::new_game::create;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("linterna-new-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn read(path: PathBuf) -> String {
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn a_standalone_copy_is_renamed_and_points_at_this_checkout() {
    let out = scratch("standalone").join("coin_rush");
    let made = create(&repo(), "coin_rush", Some(&out)).unwrap();
    assert_eq!(made, out);
    let manifest = read(out.join("Cargo.toml"));
    assert!(manifest.contains("name = \"coin_rush\""), "{manifest}");
    assert!(manifest.contains("version = \"0.1.0\""), "{manifest}");
    assert!(manifest.contains("edition = \"2024\""), "{manifest}");
    assert!(!manifest.contains(".workspace"), "{manifest}");
    assert!(manifest.trim_end().ends_with("[workspace]"), "{manifest}");
    let linterna = std::fs::canonicalize(repo().join("crates/linterna")).unwrap();
    assert!(
        manifest.contains(&format!("path = \"{}\"", linterna.display())),
        "{manifest}"
    );
    let lib = read(out.join("src/lib.rs"));
    assert!(lib.contains("pub struct CoinRush;"), "{lib}");
    assert!(
        lib.contains("const NAME: &'static str = \"coin_rush\";"),
        "{lib}"
    );
    assert!(!lib.contains("tarter"), "{lib}");
    let main = read(out.join("src/main.rs"));
    assert!(
        main.contains("coin_rush::CoinRush") && main.contains("/coin_rush.json"),
        "{main}"
    );
    assert!(out.join("coin_rush.json").exists());
    assert!(read(out.join("tests/coin_rush.rs")).contains("use coin_rush::{Config, CoinRush};"));
    std::fs::remove_dir_all(out.parent().unwrap()).unwrap();
}

#[test]
fn inside_a_repository_the_copy_stays_a_workspace_member() {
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
    assert_eq!(made, fake.join("crates/rocks"));
    let manifest = read(made.join("Cargo.toml"));
    assert!(manifest.contains("version.workspace = true"), "{manifest}");
    assert!(manifest.contains("path = \"../linterna\""), "{manifest}");
    assert!(!manifest.contains("[workspace]"), "{manifest}");
    assert!(read(made.join("src/lib.rs")).contains("pub struct Rocks;"));
    std::fs::remove_dir_all(&fake).unwrap();
}

#[test]
fn bad_or_taken_names_and_existing_folders_are_refused() {
    let out = scratch("refused");
    for name in ["Rocks", "9lives", "my-game", "", "starter", "linterna"] {
        assert!(
            create(&repo(), name, Some(&out.join("x"))).is_err(),
            "{name:?}"
        );
    }
    let error = create(&repo(), "rocks", Some(&out))
        .unwrap_err()
        .to_string();
    assert!(error.contains("already exists"), "{error}");
    std::fs::remove_dir_all(&out).unwrap();
}
