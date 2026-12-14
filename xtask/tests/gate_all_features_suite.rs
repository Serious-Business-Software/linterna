//! GF-2: the tests and answer-key checks also run each crate whose features the workspace build leaves off with
//! all of them on, so a test or a regression behind such a feature is seen.
mod support;
use std::collections::BTreeSet;
use support::TempRepo;
use xtask::gate::checks::tests::{answer_key, answer_key_with, check};
use xtask::gate::features::covered_from_tree;
use xtask::{Report, Status};

// Built from pieces so the protected check does not read these test strings as attributes.
const GATED: &str = concat!("#![cf", "g(feature = \"extra\")]\n");

const ROOT: &str = "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"3\"\n";
const A: &str = "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[features]\ndefault = []\nextra = []\n";

fn gated_test(value: i32) -> String {
    format!("{GATED}#[test]\nfn gated() {{ assert_eq!(a::f(), {value}); }}\n")
}

fn lib(value: i32) -> String {
    format!("pub fn f() -> i32 {{ {value} }}\n")
}

/// A workspace with the member `a` (feature `extra` off by default) and whatever else `files` adds.
fn workspace(repo: &TempRepo, files: &[(&str, &str)]) -> String {
    let mut all = vec![
        (".gitignore", "target\nCargo.lock\n"),
        ("Cargo.toml", ROOT),
        ("crates/a/Cargo.toml", A),
    ];
    all.extend_from_slice(files);
    repo.commit(&all)
}

fn rows(repo: &TempRepo, parent: &str, candidate: &str) -> Vec<(String, Status, String)> {
    let mut report = Report::default();
    check(&mut report, &repo.path, (parent, candidate), &[], &[]);
    report.rows
}

fn row<'a>(rows: &'a [(String, Status, String)], id: &str) -> &'a (String, Status, String) {
    rows.iter().find(|r| r.0 == id).unwrap()
}

#[test]
fn a_feature_counts_as_covered_only_when_every_build_context_has_it() {
    let set =
        |names: &[&str]| -> BTreeSet<String> { names.iter().map(|n| n.to_string()).collect() };
    assert_eq!(
        covered_from_tree("default,extra\n"),
        Some(set(&["default", "extra"]))
    );
    assert_eq!(
        covered_from_tree("default,extra\ndefault\n"),
        Some(set(&["default"]))
    );
    assert_eq!(covered_from_tree("extra\n\n"), Some(set(&[])));
    assert_eq!(covered_from_tree("\n"), Some(set(&[])));
    assert_eq!(covered_from_tree(""), None);
    assert_eq!(covered_from_tree("warning: something odd\n"), None);
    assert_eq!(covered_from_tree("a v0.1.0 (/x)\n"), None);
}

#[test]
fn a_failing_test_behind_an_uncovered_feature_fails_the_tests_row() {
    let repo = TempRepo::new();
    let parent = workspace(&repo, &[("crates/a/src/lib.rs", &lib(1))]);
    let candidate = repo.commit(&[("crates/a/tests/gated.rs", &gated_test(2))]);
    let found = rows(&repo, &parent, &candidate);
    let (_, status, detail) = row(&found, "tests");
    assert_eq!(*status, Status::Fail, "{detail}");
    assert!(detail.contains("--features extra"), "{detail}");
}

#[test]
fn a_feature_another_member_turns_on_needs_no_extra_run() {
    let repo = TempRepo::new();
    let b = "[package]\nname = \"b\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dev-dependencies]\na = { path = \"../a\", features = [\"extra\"] }\n";
    let parent = workspace(
        &repo,
        &[
            ("crates/a/src/lib.rs", &lib(1)),
            ("crates/b/Cargo.toml", b),
            ("crates/b/src/lib.rs", ""),
        ],
    );
    let candidate = repo.commit(&[("crates/a/tests/gated.rs", &gated_test(1))]);
    let found = rows(&repo, &parent, &candidate);
    let (_, status, detail) = row(&found, "tests");
    assert_eq!(*status, Status::Pass, "{detail}");
    assert!(
        detail.contains("all features already on in the workspace run: a"),
        "{detail}"
    );
    assert!(!detail.contains("(a, all features)"), "{detail}");
}

#[test]
fn a_feature_only_a_build_dependency_turns_on_is_not_covered() {
    let repo = TempRepo::new();
    let b = "[package]\nname = \"b\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[build-dependencies]\na = { path = \"../a\", features = [\"extra\"] }\n";
    let parent = workspace(
        &repo,
        &[
            ("crates/a/src/lib.rs", &lib(1)),
            ("crates/b/Cargo.toml", b),
            ("crates/b/build.rs", "fn main() {}\n"),
            ("crates/b/src/lib.rs", ""),
        ],
    );
    let candidate = repo.commit(&[("crates/a/tests/gated.rs", &gated_test(2))]);
    let found = rows(&repo, &parent, &candidate);
    let (_, status, detail) = row(&found, "tests");
    assert_eq!(*status, Status::Fail, "{detail}");
    assert!(detail.contains("--features extra"), "{detail}");
}

#[test]
fn the_answer_key_runs_the_parents_tests_behind_an_uncovered_feature() {
    let repo = TempRepo::new();
    let parent = workspace(
        &repo,
        &[
            ("crates/a/src/lib.rs", &lib(1)),
            ("crates/a/tests/gated.rs", &gated_test(1)),
        ],
    );
    let candidate = repo.commit(&[
        ("crates/a/src/lib.rs", &lib(2)),
        ("crates/a/tests/gated.rs", &gated_test(2)),
    ]);
    let result = answer_key(&repo.path, &parent, &candidate).unwrap();
    let detail = result.unwrap_err();
    assert!(detail.contains("--features extra"), "{detail}");
    // An allowed failure elsewhere cannot carry it: the override path makes no all-on run, so it is refused.
    let allowed = ["t::other".to_string()];
    let refused = answer_key_with(&repo.path, &parent, &candidate, &allowed).unwrap();
    let detail = refused.unwrap_err();
    assert!(
        detail.contains("--allow-answer-key-failure is refused"),
        "{detail}"
    );
    assert!(detail.contains('a'), "{detail}");
}

#[test]
fn a_passing_all_on_run_is_counted_in_the_row() {
    let repo = TempRepo::new();
    let parent = workspace(&repo, &[("crates/a/src/lib.rs", &lib(1))]);
    let candidate = repo.commit(&[("crates/a/tests/gated.rs", &gated_test(1))]);
    let found = rows(&repo, &parent, &candidate);
    let (_, status, detail) = row(&found, "tests");
    assert_eq!(*status, Status::Pass, "{detail}");
    assert!(detail.contains("1 passed (a, all features)"), "{detail}");
    let (_, status, detail) = row(&found, "answer_key");
    assert_eq!(*status, Status::Pass, "{detail}");
}
