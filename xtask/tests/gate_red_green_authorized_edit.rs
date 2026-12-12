//! GL-2: a plain red/green accepts an existing test a reviewer authorized editing with `--allow-protected-edits`
//! when the edit passes on both sides, as long as another changed test is red, in the serial and the parallel
//! (`red_green` target) paths. An unauthorized edit that passes on both, or an authorized one alone, still fails.
mod support;
use support::TempRepo;
use xtask::gate::checks::red_green::{RedFlags, check_flags_allowing};
use xtask::{Report, Status};

const ROOT: &str = "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"3\"\n";
const MANIFEST: &str = "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
const FIXTURE: &str = "crates/a/tests/fixture.rs";

fn base(repo: &TempRepo) -> String {
    repo.commit(&[
        (".gitignore", "target\nCargo.lock\n"),
        ("Cargo.toml", ROOT),
        ("crates/a/Cargo.toml", MANIFEST),
        ("crates/a/src/lib.rs", "pub fn limit() -> i32 { 10 }\n"),
        (
            FIXTURE,
            "#[test]\nfn too_big() { assert!(20 > a::limit()); }\n",
        ),
    ])
}

/// The behavior change raises the limit, so the fixture's value moves past it, and a new test shows the change.
fn widened(repo: &TempRepo, with_new_test: bool) -> String {
    let mut files = vec![
        ("crates/a/src/lib.rs", "pub fn limit() -> i32 { 100 }\n"),
        (
            FIXTURE,
            "#[test]\nfn too_big() { assert!(200 > a::limit()); }\n",
        ),
    ];
    if with_new_test {
        files.push((
            "crates/a/tests/raised.rs",
            "#[test]\nfn raised() { assert_eq!(a::limit(), 100); }\n",
        ));
    }
    repo.commit(&files)
}

fn row(
    repo: &TempRepo,
    c: (&str, &str),
    allowed: &[String],
    suffix: Option<&str>,
) -> (Status, String) {
    let mut report = Report::default();
    check_flags_allowing(
        &mut report,
        &repo.path,
        c,
        &RedFlags::default(),
        allowed,
        suffix,
    );
    let (name, status, detail) = report.rows.pop().unwrap();
    assert_eq!(name, "red_green");
    (status, detail)
}

#[test]
fn an_authorized_edit_may_pass_on_both_beside_a_red_test() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let candidate = widened(&repo, true);
    let allowed = vec![FIXTURE.to_string()];
    for suffix in [None, Some("red_green")] {
        let (status, detail) = row(&repo, (&parent, &candidate), &allowed, suffix);
        assert_eq!(status, Status::Pass, "{suffix:?}: {detail}");
        assert!(detail.contains("fixture.rs (passes on both)"), "{detail}");
        assert!(
            detail.contains("raised.rs (MissingSymbols)")
                || detail.contains("raised.rs (Assertion)"),
            "{detail}"
        );
    }
}

#[test]
fn an_unauthorized_edit_that_passes_on_both_fails() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let candidate = widened(&repo, true);
    let (status, detail) = row(&repo, (&parent, &candidate), &[], None);
    assert_eq!(status, Status::Fail, "{detail}");
    assert!(
        detail.contains("expected an assertion failure or a compile failure on the parent"),
        "{detail}"
    );
}

#[test]
fn an_authorized_edit_alone_does_not_count_as_a_red_test() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let candidate = widened(&repo, false);
    let allowed = vec![FIXTURE.to_string()];
    let (status, detail) = row(&repo, (&parent, &candidate), &allowed, None);
    assert_eq!(status, Status::Fail, "{detail}");
    assert!(
        detail.contains("no changed test fails on the parent"),
        "{detail}"
    );
}
