//! A new game gets only game-agnostic tests: the starter's coin tests stay behind, so nothing the new game
//! inherits becomes false once its gameplay changes (WG-8).

use std::path::{Path, PathBuf};
use xtask::new_game::create;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("linterna-agnostic-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn test_files(game: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(game.join("tests"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn a_new_game_gets_only_the_game_agnostic_tests() {
    let out = scratch("standalone").join("coin_rush");
    create(&repo(), "coin_rush", Some(&out)).unwrap();
    assert_eq!(test_files(&out), vec!["coin_rush.rs".to_string()]);
    let tests = std::fs::read_to_string(out.join("tests/coin_rush.rs")).unwrap();
    let agnostic =
        std::fs::read_to_string(repo().join("xtask/assets/new_game_test.rs.tmpl")).unwrap();
    let expected = agnostic
        .replace("Starter", "CoinRush")
        .replace("starter", "coin_rush");
    assert_eq!(tests, expected);
    for gameplay in ["coin", "speed", "round_ticks", "ticks_left"] {
        assert!(
            !tests.replace("coin_rush", "").contains(gameplay),
            "{gameplay}: {tests}"
        );
    }
    std::fs::remove_dir_all(out.parent().unwrap()).unwrap();
}

#[test]
fn inside_a_repository_the_copy_also_gets_only_the_agnostic_tests() {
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
    assert_eq!(test_files(&made), vec!["rocks.rs".to_string()]);
    let tests = std::fs::read_to_string(made.join("tests/rocks.rs")).unwrap();
    assert!(tests.contains("use rocks::{Config, Rocks};"), "{tests}");
    assert!(!tests.contains("coin"), "{tests}");
    std::fs::remove_dir_all(&fake).unwrap();
}
