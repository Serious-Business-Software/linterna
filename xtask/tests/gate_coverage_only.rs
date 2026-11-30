mod support;
use support::TempRepo;
use xtask::gate::checks::red_green::{check_coverage_only, coverage_only_violations};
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

/// The red_green row for `parent..candidate` with `--coverage-only why`.
fn row(repo: &TempRepo, parent: &str, candidate: &str) -> (Status, String) {
    let mut report = Report::default();
    check_coverage_only(&mut report, &repo.path, parent, candidate, "why", None);
    let (_, status, detail) = report.rows.pop().unwrap();
    (status, detail)
}

#[test]
fn only_new_test_dir_files_and_the_log_are_coverage_only() {
    let fine = "A\0crates/a/tests/new.rs\0A\0xtask/tests/more.rs\0A\0crates/a/tests/data/x.json\0M\0docs/LOG.md\0";
    assert!(coverage_only_violations(fine).is_empty());
    for bad in [
        "M\0crates/a/tests/t.rs\0",
        "D\0crates/a/tests/t.rs\0",
        "A\0crates/a/src/x.rs\0",
        "M\0crates/a/Cargo.toml\0",
        "M\0docs/PROCESS.md\0",
        "D\0docs/LOG.md\0",
        "A\0Crates/a/tests/new.rs\0",
    ] {
        let found = coverage_only_violations(&format!("A\0crates/a/tests/new.rs\0{bad}"));
        assert_eq!(found.len(), 1, "{bad:?}: {found:?}");
    }
}

#[test]
fn a_coverage_only_commit_passes_when_its_tests_pass_on_both_sides() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let candidate = repo.commit(&[
        (
            "crates/a/tests/more.rs",
            "#[test]\nfn more() { assert!(a::f() > 0); }\n",
        ),
        ("docs/LOG.md", "coverage\n"),
    ]);
    let (status, detail) = row(&repo, &parent, &candidate);
    assert_eq!(status, Status::Pass, "{detail}");
    assert!(detail.contains("coverage-only: why"), "{detail}");
}

#[test]
fn a_coverage_only_test_must_pass_on_the_parent_and_the_candidate() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let candidate = repo.commit(&[(
        "crates/a/tests/more.rs",
        "#[test]\nfn more() { assert_eq!(a::f(), 2); }\n",
    )]);
    let (status, detail) = row(&repo, &parent, &candidate);
    assert_eq!(status, Status::Fail, "{detail}");
}

#[test]
fn any_other_change_makes_the_flag_fail() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let candidate = repo.commit(&[
        (
            "crates/a/tests/more.rs",
            "#[test]\nfn more() { assert!(a::f() > 0); }\n",
        ),
        (
            "crates/a/src/lib.rs",
            "pub fn f() -> i32 { 1 }\npub fn g() {}\n",
        ),
    ]);
    let (status, detail) = row(&repo, &parent, &candidate);
    assert_eq!(status, Status::Fail, "{detail}");
    assert!(detail.contains("crates/a/src/lib.rs"), "{detail}");
}

/// The red_green row for `parent..candidate` with `--coverage-only why` and maybe `--no-test-reason`.
fn row_with(
    repo: &TempRepo,
    c: (&str, &str),
    why: &str,
    no_test: Option<&str>,
) -> (Status, String) {
    let mut report = Report::default();
    check_coverage_only(&mut report, &repo.path, c.0, c.1, why, no_test);
    let (_, status, detail) = report.rows.pop().unwrap();
    (status, detail)
}

#[test]
fn the_flag_needs_a_reason_real_tests_and_no_other_flag() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let empty = repo.commit(&[("crates/a/tests/none.rs", "pub fn helper() {}\n")]);
    let (status, detail) = row_with(&repo, (&parent, &empty), "why", None);
    assert_eq!(status, Status::Fail, "{detail}");
    assert!(detail.contains("no tests"), "{detail}");
    let more = repo.commit(&[(
        "crates/a/tests/more.rs",
        "#[test]\nfn more() { assert!(a::f() > 0); }\n",
    )]);
    let (status, detail) = row_with(&repo, (&empty, &more), " ", None);
    assert_eq!(status, Status::Fail, "{detail}");
    let (status, detail) = row_with(&repo, (&empty, &more), "why", Some("docs"));
    assert_eq!(status, Status::Fail, "{detail}");
    assert!(detail.contains("--no-test-reason"), "{detail}");
}

#[test]
fn a_commit_without_new_test_files_says_so() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let log = repo.commit(&[("docs/LOG.md", "x\n")]);
    let (status, detail) = row_with(&repo, (&parent, &log), "why", None);
    assert_eq!(status, Status::Fail, "{detail}");
    assert!(
        detail.contains("at least one new test file") && !detail.contains("also changed: ;"),
        "{detail}"
    );
}
