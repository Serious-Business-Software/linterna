//! F-67: under `--refactor`, each changed test may be red on the parent (a new API the refactor adds) or pass on
//! both sides (behavior kept), and every one must pass on the candidate.
mod support;
use support::TempRepo;
use xtask::gate::checks::red_green::{RedFlags, check_flags};
use xtask::{Report, Status};

const ROOT: &str = "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"3\"\n";
const MANIFEST: &str = "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";

fn base(repo: &TempRepo) -> String {
    repo.commit(&[
        (".gitignore", "target\nCargo.lock\n"),
        ("Cargo.toml", ROOT),
        ("crates/a/Cargo.toml", MANIFEST),
        ("crates/a/src/lib.rs", "pub fn f() -> i32 { 1 }\n"),
        (
            "crates/a/tests/t.rs",
            "#[test]\nfn old() { assert_eq!(a::f(), 1); }\n",
        ),
    ])
}

fn row(repo: &TempRepo, parent: &str, candidate: &str) -> (Status, String) {
    let flags = RedFlags {
        refactor: Some("one lookup".into()),
        ..RedFlags::default()
    };
    let mut report = Report::default();
    check_flags(
        &mut report,
        &repo.path,
        parent,
        candidate,
        &flags,
        Some("red_green"),
    );
    let (_, status, detail) = report.rows.pop().unwrap();
    (status, detail)
}

#[test]
fn a_refactor_may_add_a_red_test_for_a_new_api_beside_a_kept_one() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let candidate = repo.commit(&[
        ("crates/a/src/lib.rs", "pub fn f() -> i32 { g() }\npub fn g() -> i32 { 1 }\n"),
        ("crates/a/tests/t.rs", "#[test]\nfn old() { assert_eq!(a::f(), 1); }\n#[test]\nfn kept() { assert!(a::f() > 0); }\n"),
        ("crates/a/tests/g.rs", "#[test]\nfn g() { assert_eq!(a::g(), 1); }\n"),
    ]);
    let (status, detail) = row(&repo, &parent, &candidate);
    assert_eq!(status, Status::Pass, "{detail}");
    assert!(
        detail.contains("passes on both") && detail.contains("MissingSymbols"),
        "{detail}"
    );
}

#[test]
fn a_refactor_test_that_fails_on_the_candidate_still_fails() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let candidate = repo.commit(&[
        (
            "crates/a/src/lib.rs",
            "pub fn f() -> i32 { 1 }\npub fn g() -> i32 { 2 }\n",
        ),
        (
            "crates/a/tests/g.rs",
            "#[test]\nfn g() { assert_eq!(a::g(), 1); }\n",
        ),
    ]);
    let (status, detail) = row(&repo, &parent, &candidate);
    assert_eq!(status, Status::Fail, "{detail}");
}
