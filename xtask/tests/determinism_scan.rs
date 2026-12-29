mod support;

use std::path::PathBuf;
use std::process::Command;
use support::TempRepo;
use xtask::check_determinism::scan_paths;
use xtask::gate::checks::static_checks::{hash_map_failures, hash_map_violations};

#[test]
fn hash_map_and_hash_set_tokens_are_found_outside_comments_and_strings() {
    let src = "\
use std::collections::{BTreeMap, BTreeSet, HashMap};
// HashMap in a line comment
/* HashSet in a block comment */
let s = \"HashMap and HashSet in a string\";
let r = r#\"HashMap in a raw string\"#;
let map: std::collections::HashMap<u32, u32> = HashMap::new();
let set: HashSet<u32> = HashSet::new();
let custom = MyHashMap::new();
let ordered = BTreeMap::<u32, u32>::new();
let ordered_set = BTreeSet::<u32>::new();
let raw_mod = std::collections::hash_map::Entry::Vacant;
let raw_set = std::collections::hash_set::Iter;
";
    assert_eq!(hash_map_violations(src), vec![1, 6, 7, 11, 12]);
}

#[test]
fn hash_map_scan_covers_engine_deterministic_crates_only() {
    let repo = TempRepo::new();
    repo.commit(&[
        (
            "crates/fixed/src/lib.rs",
            "use std::collections::HashMap;\n",
        ),
        (
            "crates/sim/src/lib.rs",
            "pub fn s() { let _: HashSet<u8>; }\n",
        ),
        (
            "crates/render/src/lib.rs",
            "use std::collections::HashMap;\n",
        ),
        (
            "crates/fixed/tests/t.rs",
            "use std::collections::HashMap;\n",
        ),
    ]);
    let found = hash_map_failures(&repo.path);
    for file in ["crates/fixed/src/lib.rs", "crates/sim/src/lib.rs"] {
        assert!(
            found.iter().any(|f| f.starts_with(&format!("{file}:1:"))),
            "{file} not flagged: {found:?}"
        );
    }
    assert!(
        !found.iter().any(|f| f.contains("crates/render/")),
        "{found:?}"
    );
    assert!(!found.iter().any(|f| f.contains("/tests/")), "{found:?}");
}

#[test]
fn scan_paths_checks_game_crate_for_floats_and_hash_maps() {
    let repo = TempRepo::new();
    repo.commit(&[
        (
            "my_game/src/lib.rs",
            "pub fn tick(x: f32) {\n    let _m = std::collections::HashMap::<u32, u32>::new();\n    let _y = 1.5;\n}\n",
        ),
        ("my_game/src/clean.rs", "pub fn ok() -> i32 { 42 }\n"),
        ("my_game/tests/gameplay.rs", "pub fn test_float() -> f64 { 0.5 }\n"),
        ("my_game/target/generated.rs", "use std::collections::HashSet;\n"),
        ("clean_game/src/lib.rs", "use std::collections::BTreeMap;\npub fn tick() -> i32 { 1 }\n"),
    ]);

    let game_dir = repo.path.join("my_game");
    let findings = scan_paths(&[game_dir]).expect("scan should succeed");
    assert_eq!(findings.len(), 3, "{findings:?}");
    assert!(
        findings[0].contains("src/lib.rs:1:") && findings[0].contains("float"),
        "{findings:?}"
    );
    assert!(
        findings[1].contains("src/lib.rs:2:") && findings[1].contains("HashMap"),
        "{findings:?}"
    );
    assert!(
        findings[2].contains("src/lib.rs:3:") && findings[2].contains("float"),
        "{findings:?}"
    );

    let clean = scan_paths(&[repo.path.join("clean_game")]).expect("scan should succeed");
    assert!(clean.is_empty(), "{clean:?}");
}

#[test]
fn scan_paths_handles_single_file_and_deduplicates_overlapping_inputs() {
    let repo = TempRepo::new();
    repo.commit(&[("my_game/src/rules.rs", "pub fn tick() { let _ = 2.0; }\n")]);
    let dir = repo.path.join("my_game");
    let file = dir.join("src/rules.rs");
    let findings = scan_paths(&[dir, file]).expect("scan should succeed");
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert!(findings[0].contains("rules.rs:1:"), "{findings:?}");
}

#[test]
fn scan_paths_rejects_empty_missing_and_non_rust_inputs() {
    let repo = TempRepo::new();
    repo.commit(&[("my_game/Cargo.toml", "[package]\nname = \"my_game\"\n")]);

    assert!(scan_paths(&[]).is_err(), "empty paths should fail");
    assert!(
        scan_paths(&[repo.path.join("does_not_exist")]).is_err(),
        "missing path should fail"
    );
    assert!(
        scan_paths(&[repo.path.join("my_game/Cargo.toml")]).is_err(),
        "explicit non-Rust file should fail"
    );
    assert!(
        scan_paths(&[PathBuf::from("my_game/missing.rs")]).is_err(),
        "missing file should fail"
    );
}

#[test]
fn scan_paths_skips_symlinks_inside_directories() {
    let repo = TempRepo::new();
    repo.commit(&[
        ("my_game/src/lib.rs", "pub fn ok() -> i32 { 1 }\n"),
        ("outside/bad.rs", "pub fn bad() -> f32 { 1.0 }\n"),
    ]);
    #[cfg(unix)]
    std::os::unix::fs::symlink(
        repo.path.join("outside/bad.rs"),
        repo.path.join("my_game/src/linked.rs"),
    )
    .expect("create symlink");

    let findings = scan_paths(&[repo.path.join("my_game")]).expect("scan should succeed");
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn cli_check_determinism_exits_zero_for_clean_and_nonzero_for_violations() {
    let repo = TempRepo::new();
    repo.commit(&[
        ("clean/src/lib.rs", "pub fn tick() -> i32 { 7 }\n"),
        (
            "dirty/src/lib.rs",
            "pub fn tick() -> f32 { 1.0 }\nuse std::collections::HashSet;\n",
        ),
    ]);
    let bin = env!("CARGO_BIN_EXE_xtask");

    let ok = Command::new(bin)
        .args([
            "check-determinism",
            repo.path.join("clean").to_str().unwrap(),
        ])
        .output()
        .expect("run xtask");
    assert!(
        ok.status.success(),
        "expected success: stdout={} stderr={}",
        String::from_utf8_lossy(&ok.stdout),
        String::from_utf8_lossy(&ok.stderr)
    );

    let bad = Command::new(bin)
        .args([
            "check-determinism",
            repo.path.join("dirty").to_str().unwrap(),
        ])
        .output()
        .expect("run xtask");
    assert!(!bad.status.success(), "expected failure for dirty crate");
    let stderr = String::from_utf8_lossy(&bad.stderr);
    assert!(
        stderr.contains("src/lib.rs:1:") && stderr.contains("float"),
        "{stderr}"
    );
    assert!(
        stderr.contains("src/lib.rs:2:") && stderr.contains("HashMap"),
        "{stderr}"
    );
}
