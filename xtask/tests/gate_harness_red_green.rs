//! F-68: a merged-harness crate runs one changed module by itself, so a sibling module cannot change the verdict,
//! and the coverage-only and refactor paths use the same single-module harness.
mod support;
use support::TempRepo;
use xtask::gate::checks::red_green::{RedFlags, TestFile, check_flags, red_then_green};
use xtask::{Report, Status};

const ROOT: &str = "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"3\"\n";
const MANIFEST: &str = "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\nautotests = false\n\n[[test]]\nname = \"a_tests\"\npath = \"tests/suite/main.rs\"\n";

fn harness(stems: &[&str]) -> String {
    stems
        .iter()
        .map(|s| format!("#[path = \"../{s}.rs\"]\nmod {s};\n"))
        .collect()
}

fn base(repo: &TempRepo) -> String {
    repo.commit(&[
        (".gitignore", "target\nCargo.lock\n"),
        ("Cargo.toml", ROOT),
        ("crates/a/Cargo.toml", MANIFEST),
        ("crates/a/src/lib.rs", "pub fn f() -> i32 { 1 }\n"),
        (
            "crates/a/tests/one.rs",
            "#[test]\nfn one() { assert_eq!(a::f(), 1); }\n",
        ),
        (
            "crates/a/tests/two.rs",
            "#[test]\nfn two() { assert_eq!(a::f(), 1); }\n",
        ),
        ("crates/a/tests/suite/main.rs", &harness(&["one", "two"])),
    ])
}

fn file(status: &str, path: &str, stem: &str) -> TestFile {
    TestFile {
        status: status.into(),
        path: path.into(),
        krate: "a".into(),
        stem: stem.into(),
    }
}

#[test]
fn one_module_is_red_on_the_parent_and_green_on_the_candidate_even_when_a_sibling_fails() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let candidate = repo.commit(&[
        ("crates/a/src/lib.rs", "pub fn f() -> i32 { 2 }\n"),
        (
            "crates/a/tests/one.rs",
            "#[test]\nfn one() { assert_eq!(a::f(), 2); }\n",
        ),
    ]);
    let done = red_then_green(
        &repo.path,
        &parent,
        &candidate,
        &file("M", "crates/a/tests/one.rs", "one"),
        &[],
    )
    .unwrap();
    assert!(done.contains("crates/a/tests/one.rs"), "{done}");
    assert!(done.contains("Assertion"), "{done}");
}

#[test]
fn coverage_only_accepts_a_new_test_file_with_its_harness_pair() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let candidate = repo.commit(&[
        (
            "crates/a/tests/three.rs",
            "#[test]\nfn three() { assert_eq!(a::f(), 1); }\n",
        ),
        (
            "crates/a/tests/suite/main.rs",
            &harness(&["one", "two", "three"]),
        ),
    ]);
    let flags = RedFlags {
        coverage_only: Some("adds tests".into()),
        ..RedFlags::default()
    };
    for suffix in [None, Some("red_green")] {
        let mut report = Report::default();
        check_flags(&mut report, &repo.path, &parent, &candidate, &flags, suffix);
        let (_, status, detail) = report.rows.pop().unwrap();
        assert_eq!(status, Status::Pass, "{suffix:?}: {detail}");
        assert!(detail.contains("coverage-only: adds tests"), "{detail}");
    }
}

#[test]
fn refactor_runs_the_changed_module_alone_on_both_sides() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let candidate = repo.commit(&[
        ("crates/a/src/lib.rs", "pub fn f() -> i32 { 0 + 1 }\n"),
        (
            "crates/a/tests/one.rs",
            "#[test]\nfn one() { assert!(a::f() >= 1); }\n",
        ),
    ]);
    let flags = RedFlags {
        refactor: Some("same behavior".into()),
        ..RedFlags::default()
    };
    let mut report = Report::default();
    check_flags(
        &mut report,
        &repo.path,
        &parent,
        &candidate,
        &flags,
        Some("red_green"),
    );
    let (_, status, detail) = report.rows.pop().unwrap();
    assert_eq!(status, Status::Pass, "{detail}");
    assert!(detail.contains("refactor: same behavior"), "{detail}");
}
