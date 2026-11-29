mod support;

use std::path::Path;
use support::TempRepo;
use xtask::gate::checks::red_green::{TestFile, changed_support_files, red_then_green};
use xtask::gate::checks::tests::answer_key;

const ROOT: &str = "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"3\"\n";
const MANIFEST: &str = "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";

fn lib(value: i32) -> String {
    format!("pub fn f() -> i32 {{ {value} }}\n")
}

fn base(repo: &TempRepo, value: i32, test: &str) -> String {
    repo.commit(&[
        (".gitignore", "target\nCargo.lock\n"),
        ("Cargo.toml", ROOT),
        ("crates/a/Cargo.toml", MANIFEST),
        ("crates/a/src/lib.rs", &lib(value)),
        ("crates/a/tests/t.rs", test),
    ])
}

fn test_file(status: &str, stem: &str) -> TestFile {
    TestFile {
        status: status.into(),
        path: format!("crates/a/tests/{stem}.rs"),
        krate: "a".into(),
        stem: stem.into(),
    }
}

fn worktree_status(repo: &TempRepo, rev: &str) -> String {
    let wt = repo
        .path
        .join(".worktrees")
        .join(format!("gate-{}", &rev[..12]));
    let out = std::process::Command::new("git")
        .current_dir(wt)
        .args(["status", "--porcelain"])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn support_files_beside_a_test_are_listed() {
    let status = "A\0crates/a/tests/new.rs\0A\0crates/a/tests/support/mod.rs\0M\0xtask/tests/support/x.rs\0A\0crates/a/src/lib.rs\0M\0crates/a/tests/data.txt\0";
    let files = changed_support_files(status);
    let paths: Vec<&str> = files.iter().map(|(_, p)| p.as_str()).collect();
    assert_eq!(
        paths,
        vec![
            "crates/a/tests/support/mod.rs",
            "xtask/tests/support/x.rs",
            "crates/a/tests/data.txt"
        ]
    );
}

#[test]
fn red_then_green_runs_red_on_the_parent_and_restores_it() {
    let repo = TempRepo::new();
    let parent = base(&repo, 1, "#[test]\nfn old() { assert_eq!(a::f(), 1); }\n");
    let candidate = repo.commit(&[
        ("crates/a/src/lib.rs", &lib(2)),
        (
            "crates/a/tests/new.rs",
            "mod support;\n#[test]\nfn new() { assert_eq!(a::f(), support::two()); }\n",
        ),
        (
            "crates/a/tests/support/mod.rs",
            "pub fn two() -> i32 { 2 }\n",
        ),
        (
            "crates/a/tests/t.rs",
            "#[test]\nfn old() { assert_eq!(a::f(), 2); }\n",
        ),
    ]);
    let support = changed_support_files("A\0crates/a/tests/support/mod.rs\0");
    let done = red_then_green(
        &repo.path,
        &parent,
        &candidate,
        &test_file("A", "new"),
        &support,
    )
    .unwrap();
    assert!(done.contains("Assertion"), "{done}");
    assert_eq!(
        worktree_status(&repo, &parent),
        "",
        "parent worktree not restored"
    );
}

#[test]
fn a_new_test_that_already_passes_on_the_parent_is_rejected() {
    let repo = TempRepo::new();
    let parent = base(&repo, 1, "#[test]\nfn old() { assert_eq!(a::f(), 1); }\n");
    let candidate = repo.commit(&[(
        "crates/a/tests/new.rs",
        "#[test]\nfn new() { assert_eq!(a::f(), 1); }\n",
    )]);
    let err =
        red_then_green(&repo.path, &parent, &candidate, &test_file("A", "new"), &[]).unwrap_err();
    assert!(format!("{err:#}").contains("Passed"), "{err:#}");
    assert_eq!(worktree_status(&repo, &parent), "");
}

fn answer_worktrees(repo: &TempRepo) -> bool {
    let list = std::process::Command::new("git")
        .current_dir(&repo.path)
        .args(["worktree", "list"])
        .output()
        .unwrap();
    String::from_utf8_lossy(&list.stdout).contains("gate-answer")
}

#[test]
fn answer_key_fails_when_a_candidate_weakens_its_own_test() {
    let repo = TempRepo::new();
    let parent = base(&repo, 1, "#[test]\nfn old() { assert_eq!(a::f(), 1); }\n");
    let candidate = repo.commit(&[
        ("crates/a/src/lib.rs", &lib(2)),
        (
            "crates/a/tests/t.rs",
            "#[test]\nfn old() { assert!(true); }\n",
        ),
    ]);
    let result = answer_key(&repo.path, &parent, &candidate).unwrap();
    assert!(result.is_err(), "{result:?}");
    assert!(!answer_worktrees(&repo));
    assert!(
        !Path::new(&repo.path)
            .join(".worktrees")
            .join(format!("gate-answer-{}", &candidate[..12]))
            .exists()
    );
}

#[test]
fn answer_key_passes_a_normal_candidate_and_restores_deleted_tests() {
    let repo = TempRepo::new();
    let parent = base(&repo, 1, "#[test]\nfn old() { assert_eq!(a::f(), 1); }\n");
    repo.git(&["rm", "-q", "crates/a/tests/t.rs"]);
    let candidate = repo.commit(&[
        (
            "crates/a/src/lib.rs",
            "pub fn f() -> i32 { 1 }\npub fn g() -> i32 { 3 }\n",
        ),
        (
            "crates/a/tests/extra.rs",
            "#[test]\nfn extra() { assert_eq!(a::g(), 3); }\n",
        ),
    ]);
    let result = answer_key(&repo.path, &parent, &candidate).unwrap();
    assert!(result.is_ok(), "{result:?}");
    assert!(!answer_worktrees(&repo));
}
