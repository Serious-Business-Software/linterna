//! F-68: an existing harness may only grow a pair for a test file this commit adds; every other edit stays a
//! protected-file violation.
mod support;
use support::TempRepo;
use xtask::protected_violations;

const ROOT: &str = "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"3\"\n";
const MANIFEST: &str = "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\nautotests = false\n\n[[test]]\nname = \"a_tests\"\npath = \"tests/suite/main.rs\"\n";

fn harness(stems: &[&str]) -> String {
    stems
        .iter()
        .map(|s| format!("#[path = \"../{s}.rs\"]\nmod {s};\n"))
        .collect()
}

fn base(repo: &TempRepo, stems: &[&str]) -> String {
    let mut files = vec![
        (".gitignore", "target\nCargo.lock\n"),
        ("Cargo.toml", ROOT),
        ("crates/a/Cargo.toml", MANIFEST),
        ("crates/a/src/lib.rs", "pub fn f() -> i32 { 1 }\n"),
        (
            "crates/a/tests/suite/main.rs",
            Box::leak(harness(stems).into_boxed_str()),
        ),
    ];
    for stem in stems {
        files.push((
            Box::leak(format!("crates/a/tests/{stem}.rs").into_boxed_str()),
            Box::leak(
                format!("#[test]\nfn {stem}() {{ assert_eq!(a::f(), 1); }}\n").into_boxed_str(),
            ),
        ));
    }
    repo.commit(&files)
}

#[test]
fn an_added_test_file_and_its_added_pair_pass() {
    let repo = TempRepo::new();
    let parent = base(&repo, &["one", "two"]);
    let candidate = repo.commit(&[
        (
            "crates/a/tests/three.rs",
            "#[test]\nfn three() { assert_eq!(a::f(), 1); }\n",
        ),
        (
            "crates/a/tests/suite/main.rs",
            "#[path = \"../one.rs\"]\nmod one;\n#[path = \"../two.rs\"]\nmod two;\n#[path = \"../three.rs\"]\nmod three;\n",
        ),
    ]);
    let found = protected_violations(&repo.path, &parent, &candidate).unwrap();
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_removed_pair_fails() {
    let repo = TempRepo::new();
    let parent = base(&repo, &["one", "two"]);
    let candidate = repo.commit(&[("crates/a/tests/suite/main.rs", &harness(&["one"]))]);
    let found = protected_violations(&repo.path, &parent, &candidate).unwrap();
    assert!(
        found
            .iter()
            .any(|v| v.contains("harness lines may not be removed")),
        "{found:?}"
    );
}

#[test]
fn a_reordered_pair_fails() {
    let repo = TempRepo::new();
    let parent = base(&repo, &["one", "two"]);
    let candidate = repo.commit(&[("crates/a/tests/suite/main.rs", &harness(&["two", "one"]))]);
    let found = protected_violations(&repo.path, &parent, &candidate).unwrap();
    assert!(!found.is_empty(), "{found:?}");
}

#[test]
fn a_pair_for_an_existing_file_fails() {
    let repo = TempRepo::new();
    let parent = base(&repo, &["one", "two"]);
    let candidate = repo.commit(&[(
        "crates/a/tests/suite/main.rs",
        "#[path = \"../one.rs\"]\nmod one;\n#[path = \"../two.rs\"]\nmod two;\n#[path = \"../two.rs\"]\nmod two;\n",
    )]);
    let found = protected_violations(&repo.path, &parent, &candidate).unwrap();
    assert!(!found.is_empty(), "{found:?}");
}

#[test]
fn an_added_comment_or_a_deleted_harness_fails() {
    let repo = TempRepo::new();
    let parent = base(&repo, &["one", "two"]);
    let commented = repo.commit(&[(
        "crates/a/tests/suite/main.rs",
        &format!("// added\n{}", harness(&["one", "two"])),
    )]);
    let found = protected_violations(&repo.path, &parent, &commented).unwrap();
    assert!(!found.is_empty(), "{found:?}");
    std::fs::remove_file(repo.path.join("crates/a/tests/suite/main.rs")).unwrap();
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-q", "-m", "delete"]);
    let deleted = repo.git(&["rev-parse", "HEAD"]);
    let found = protected_violations(&repo.path, &commented, &deleted).unwrap();
    assert!(!found.is_empty(), "{found:?}");
}
