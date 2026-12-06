//! F-66: `--refactor <why>` accepts a behavior-preserving commit whose changed tests pass on the parent and the
//! candidate, in the serial and the parallel (`red_green` target) paths, and the answer key keeps the candidate's
//! version of a test file a reviewer authorized with `--allow-protected-edits`.
mod support;
use clap::{Args, FromArgMatches};
use support::TempRepo;
use xtask::gate::GateArgs;
use xtask::gate::checks::red_green::{RedFlags, check_flags};
use xtask::gate::checks::tests::answer_key_keeping;
use xtask::gate::remote::forwarded;
use xtask::{Report, Status};

const ROOT: &str = "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"3\"\n";
const MANIFEST: &str = "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";

fn base(repo: &TempRepo) -> String {
    repo.commit(&[
        (".gitignore", "target\nCargo.lock\n"),
        ("Cargo.toml", ROOT),
        ("crates/a/Cargo.toml", MANIFEST),
        (
            "crates/a/src/lib.rs",
            "pub fn f() -> i32 { 1 }\npub fn old_name() -> i32 { f() }\n",
        ),
        (
            "crates/a/tests/t.rs",
            "#[test]\nfn old() { assert_eq!(a::old_name(), 1); }\n",
        ),
    ])
}

/// A refactor: the source changes, and the existing test is moved off the alias the commit removes.
fn refactor(repo: &TempRepo) -> String {
    repo.commit(&[
        ("crates/a/src/lib.rs", "pub fn f() -> i32 { 0 + 1 }\n"),
        (
            "crates/a/tests/t.rs",
            "#[test]\nfn old() { assert_eq!(a::f(), 1); }\n",
        ),
    ])
}

fn flags(refactor: Option<&str>, coverage: Option<&str>, no_test: Option<&str>) -> RedFlags {
    RedFlags {
        no_test_reason: no_test.map(String::from),
        coverage_only: coverage.map(String::from),
        refactor: refactor.map(String::from),
    }
}

fn row(repo: &TempRepo, c: (&str, &str), f: &RedFlags, suffix: Option<&str>) -> (Status, String) {
    let mut report = Report::default();
    check_flags(&mut report, &repo.path, c.0, c.1, f, suffix);
    let (name, status, detail) = report.rows.pop().unwrap();
    assert_eq!(name, "red_green");
    (status, detail)
}

#[test]
fn a_refactor_passes_when_its_changed_tests_pass_on_both_sides() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let candidate = refactor(&repo);
    let f = flags(Some("same behavior"), None, None);
    for suffix in [None, Some("red_green")] {
        let (status, detail) = row(&repo, (&parent, &candidate), &f, suffix);
        assert_eq!(status, Status::Pass, "{suffix:?}: {detail}");
        assert!(detail.contains("refactor: same behavior"), "{detail}");
    }
}

#[test]
fn a_refactor_test_that_fails_on_the_parent_fails_the_flag() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let candidate = repo.commit(&[
        ("crates/a/src/lib.rs", "pub fn f() -> i32 { 2 }\n"),
        (
            "crates/a/tests/t.rs",
            "#[test]\nfn old() { assert_eq!(a::f(), 2); }\n",
        ),
    ]);
    let (status, detail) = row(
        &repo,
        (&parent, &candidate),
        &flags(Some("why"), None, None),
        None,
    );
    assert_eq!(status, Status::Fail, "{detail}");
}

#[test]
fn a_refactor_needs_a_reason_a_changed_test_and_no_other_red_green_flag() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let source_only = repo.commit(&[(
        "crates/a/src/lib.rs",
        "pub fn f() -> i32 { 0 + 1 }\npub fn old_name() -> i32 { f() }\n",
    )]);
    let (status, detail) = row(
        &repo,
        (&parent, &source_only),
        &flags(Some("why"), None, None),
        None,
    );
    assert_eq!(status, Status::Fail, "{detail}");
    assert!(
        detail.contains("at least one changed test file"),
        "{detail}"
    );
    let candidate = refactor(&repo);
    let c = (source_only.as_str(), candidate.as_str());
    for (f, needle) in [
        (flags(Some(" "), None, None), "needs a reason"),
        (flags(Some("why"), Some("tests"), None), "--coverage-only"),
        (flags(Some("why"), None, Some("docs")), "--no-test-reason"),
    ] {
        let (status, detail) = row(&repo, c, &f, None);
        assert_eq!(status, Status::Fail, "{detail}");
        assert!(detail.contains(needle), "{needle}: {detail}");
    }
}

#[test]
fn coverage_only_also_holds_in_the_parallel_stage() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let candidate = repo.commit(&[(
        "crates/a/tests/more.rs",
        "#[test]\nfn more() { assert!(a::f() > 0); }\n",
    )]);
    let f = flags(None, Some("adds tests"), None);
    let (status, detail) = row(&repo, (&parent, &candidate), &f, Some("red_green"));
    assert_eq!(status, Status::Pass, "{detail}");
    assert!(detail.contains("coverage-only: adds tests"), "{detail}");
}

#[test]
fn the_answer_key_keeps_a_reviewer_authorized_test_edit() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let candidate = refactor(&repo);
    let strict = answer_key_keeping(&repo.path, &parent, &candidate, &[], &[]).unwrap();
    assert!(
        strict.is_err(),
        "the parent's test calls the removed alias: {strict:?}"
    );
    let kept = ["crates/a/tests/t.rs".to_string()];
    let passed = answer_key_keeping(&repo.path, &parent, &candidate, &[], &kept).unwrap();
    let detail = passed.expect("the authorized edit is kept from the candidate");
    assert!(detail.contains("crates/a/tests/t.rs"), "{detail}");
}

#[test]
fn refactor_is_forwarded_to_the_remote_gate() {
    let matches = GateArgs::augment_args(clap::Command::new("gate")).get_matches_from([
        "gate",
        "--refactor",
        "same behavior",
        "--local",
    ]);
    let args = GateArgs::from_arg_matches(&matches).unwrap();
    assert_eq!(forwarded(&args), ["--refactor", "same behavior"]);
}
