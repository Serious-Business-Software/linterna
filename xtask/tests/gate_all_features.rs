//! GF: the gate runs tests with every feature a crate declares turned on, so a test behind a non-default feature
//! is red on the parent and green on the candidate like any other.
mod support;
use serde_json::json;
use support::TempRepo;
use xtask::gate::checks::red_green::{RedFlags, TestFile, check_flags_allowing, red_then_green};
use xtask::gate::features::extra_features;
use xtask::{Report, Status};

// Built from pieces so the protected check does not read these test strings as attributes.
const GATED: &str = concat!("#![cf", "g(feature = \"extra\")]\n");
const GATED_ITEM: &str = concat!("#[cf", "g(feature = \"extra\")]\n");

const ROOT: &str = "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"3\"\n";
const PLAIN: &str = "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";

fn manifest(features: &str) -> String {
    format!("{PLAIN}\n[features]\n{features}")
}

fn gated_test(value: i32) -> String {
    format!("{GATED}#[test]\nfn gated() {{ assert_eq!(a::f(), {value}); }}\n")
}

fn base(repo: &TempRepo, features: &str) -> String {
    repo.commit(&[
        (".gitignore", "target\nCargo.lock\n"),
        ("Cargo.toml", ROOT),
        ("crates/a/Cargo.toml", &manifest(features)),
        ("crates/a/src/lib.rs", "pub fn f() -> i32 { 1 }\n"),
    ])
}

fn file(status: &str) -> TestFile {
    TestFile {
        status: status.into(),
        path: "crates/a/tests/gated.rs".into(),
        krate: "a".into(),
        stem: "gated".into(),
    }
}

#[test]
fn extras_are_every_declared_feature_but_default_minus_the_skipped_ones() {
    let package = json!({
        "name": "a",
        "features": {
            "default": ["base", "dep:x"],
            "base": ["chained", "y?/z"],
            "chained": [],
            "y": ["dep:y"],
            "loud": ["w/z"],
            "w": [],
            "mobile": []
        }
    });
    assert_eq!(
        extra_features(&package, &[]),
        ["base", "chained", "loud", "mobile", "w", "y"]
    );
    // A skipped feature goes, and so does every feature that would turn it back on.
    assert_eq!(
        extra_features(&package, &[("a", "mobile"), ("a", "chained"), ("b", "y")]),
        ["loud", "w", "y"]
    );
    assert!(extra_features(&json!({"name": "a", "features": {}}), &[]).is_empty());
}

#[test]
fn a_test_behind_a_feature_off_by_default_is_red_on_the_parent() {
    let repo = TempRepo::new();
    let parent = base(&repo, "default = []\nextra = []\n");
    let candidate = repo.commit(&[
        ("crates/a/src/lib.rs", "pub fn f() -> i32 { 2 }\n"),
        ("crates/a/tests/gated.rs", &gated_test(2)),
    ]);
    let done = red_then_green(&repo.path, &parent, &candidate, &file("A"), &[]).unwrap();
    assert!(done.contains("Assertion"), "{done}");
    assert!(done.contains("features extra"), "{done}");
}

#[test]
fn a_feature_the_candidate_adds_makes_its_gated_test_red_and_still_runs_it() {
    let repo = TempRepo::new();
    let parent = base(&repo, "default = []\n");
    let candidate = repo.commit(&[
        (
            "crates/a/Cargo.toml",
            &manifest("default = []\nextra = []\n"),
        ),
        ("crates/a/tests/gated.rs", &gated_test(1)),
    ]);
    let done = red_then_green(&repo.path, &parent, &candidate, &file("A"), &[]).unwrap();
    assert!(done.contains("MissingSymbols"), "{done}");
    // The same file failing on the candidate is refused: the candidate run is a real run of the gated test.
    let broken = repo.commit(&[("crates/a/tests/gated.rs", &gated_test(5))]);
    assert!(red_then_green(&repo.path, &parent, &broken, &file("A"), &[]).is_err());
}

#[test]
fn a_new_feature_does_not_excuse_a_test_that_already_passes_on_the_parent() {
    let repo = TempRepo::new();
    let parent = base(&repo, "default = []\n");
    let open = "#[test]\nfn plain() { assert_eq!(a::f(), 1); }\n";
    let candidate = repo.commit(&[
        (
            "crates/a/Cargo.toml",
            &manifest("default = []\nextra = []\n"),
        ),
        (
            "crates/a/tests/gated.rs",
            &format!("{open}{GATED_ITEM}#[test]\nfn gated() {{ assert_eq!(a::f(), 1); }}\n"),
        ),
    ]);
    let refused = red_then_green(&repo.path, &parent, &candidate, &file("A"), &[]).unwrap_err();
    assert!(format!("{refused:#}").contains("Passed"), "{refused:#}");
}

#[test]
fn an_authorized_edit_that_gates_a_file_on_a_new_feature_is_not_red() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[
        (".gitignore", "target\nCargo.lock\n"),
        ("Cargo.toml", ROOT),
        ("crates/a/Cargo.toml", &manifest("default = []\n")),
        ("crates/a/src/lib.rs", "pub fn f() -> i32 { 1 }\n"),
        (
            "crates/a/tests/gated.rs",
            "#[test]\nfn plain() { assert_eq!(a::f(), 1); }\n",
        ),
    ]);
    let candidate = repo.commit(&[
        (
            "crates/a/Cargo.toml",
            &manifest("default = []\nextra = []\n"),
        ),
        ("crates/a/tests/gated.rs", &gated_test(1)),
    ]);
    let mut report = Report::default();
    let allowed = ["crates/a/tests/gated.rs".to_string()];
    let flags = RedFlags::default();
    check_flags_allowing(
        &mut report,
        &repo.path,
        (&parent, &candidate),
        &flags,
        &allowed,
        None,
    );
    let (_, status, detail) = &report.rows[0];
    assert_eq!(*status, Status::Fail, "{detail}");
    assert!(
        detail.contains("no changed test fails on the parent"),
        "{detail}"
    );
}
