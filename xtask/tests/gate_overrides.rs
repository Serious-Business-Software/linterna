mod support;
use support::TempRepo;
use xtask::gate::checks::protected::check_allowing;
use xtask::{Report, Status};

/// The protected row for a candidate that edits two protected files, with `allowed` named by the reviewer.
fn row(allowed: &[&str]) -> (Status, String) {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("scenarios/a.json", "1\n"), ("scenarios/b.json", "1\n")]);
    let candidate = repo.commit(&[("scenarios/a.json", "2\n"), ("scenarios/b.json", "2\n")]);
    let allowed: Vec<String> = allowed.iter().map(|s| s.to_string()).collect();
    let mut report = Report::default();
    check_allowing(&mut report, &repo.path, &parent, &candidate, &allowed);
    let (_, status, detail) = report.rows.pop().unwrap();
    (status, detail)
}

#[test]
fn only_violations_on_named_paths_are_overridden() {
    let (status, detail) = row(&["scenarios/a.json"]);
    assert_eq!(status, Status::Fail, "{detail}");
    assert!(detail.starts_with("scenarios/b.json"), "{detail}");
    let (status, detail) = row(&["scenarios/a.json", "scenarios/b.json"]);
    assert_eq!(status, Status::Pass, "{detail}");
    assert!(
        detail.contains("overridden by --allow-protected-edits"),
        "{detail}"
    );
}

#[test]
fn no_path_or_a_prefix_overrides_nothing() {
    for allowed in [&[][..], &["scenarios"][..], &["scenarios/a"][..]] {
        let (status, detail) = row(allowed);
        assert_eq!(status, Status::Fail, "{allowed:?}: {detail}");
    }
}

#[test]
fn an_allowed_path_must_equal_the_violations_own_path() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("scenarios/a.json", "1\n"), ("scenarios/xa.json", "1\n")]);
    let candidate = repo.commit(&[("scenarios/xa.json", "2\n")]);
    for allowed in [&["a.json"][..], &["scenarios/a.json"][..], &["xa.json"][..]] {
        let allowed: Vec<String> = allowed.iter().map(|s| s.to_string()).collect();
        let mut report = Report::default();
        check_allowing(&mut report, &repo.path, &parent, &candidate, &allowed);
        let (_, status, detail) = report.rows.pop().unwrap();
        assert_eq!(status, Status::Fail, "{allowed:?}: {detail}");
    }
}

#[test]
fn a_symlink_is_never_overridden() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("docs/a.md", "x\n")]);
    std::os::unix::fs::symlink("a.md", repo.path.join("docs/link")).unwrap();
    let candidate = repo.commit(&[]);
    let mut report = Report::default();
    let allowed = vec!["docs/link".to_string()];
    check_allowing(&mut report, &repo.path, &parent, &candidate, &allowed);
    let (_, status, detail) = report.rows.pop().unwrap();
    assert_eq!(status, Status::Fail, "{detail}");
}

const ROOT: &str = "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n";
const PKG: &str = "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";

/// The targets row for a candidate made of `files` on a one-crate workspace, with `allowed` named by the reviewer.
fn targets_row(files: &[(&str, &str)], allowed: &[&str]) -> (Status, String) {
    let repo = TempRepo::new();
    let parent = repo.commit(&[
        (".gitignore", "target\nCargo.lock\n"),
        ("Cargo.toml", ROOT),
        ("crates/a/Cargo.toml", PKG),
        ("crates/a/src/lib.rs", "pub fn f() {}\n"),
        ("crates/a/tests/steer.rs", "#[test]\nfn t() {}\n"),
    ]);
    let candidate = repo.commit(files);
    let allowed: Vec<String> = allowed.iter().map(|s| s.to_string()).collect();
    let mut report = Report::default();
    xtask::gate::checks::targets::check_allowing(
        &mut report,
        &repo.path,
        &parent,
        &candidate,
        &allowed,
        &[],
    );
    let (_, status, detail) = report.rows.pop().unwrap();
    (status, detail)
}

#[test]
fn a_named_manifest_overrides_its_own_target_findings_only_exactly() {
    let older = PKG.replace("2024", "2021");
    let edition = [("crates/a/Cargo.toml", older.as_str())];
    let (status, detail) = targets_row(&edition, &["crates/a/Cargo.toml"]);
    assert_eq!(status, Status::Pass, "{detail}");
    for allowed in [&["a/Cargo.toml"][..], &["crates/a"][..], &[][..]] {
        let (status, detail) = targets_row(&edition, allowed);
        assert_eq!(status, Status::Fail, "{allowed:?}: {detail}");
    }
}

#[test]
fn build_time_targets_required_features_and_escaping_paths_are_never_overridden() {
    let features = format!(
        "{PKG}[features]\nx = []\n[[test]]\nname = \"steer\"\nrequired-features = [\"x\"]\n"
    );
    let outside = format!("{PKG}[lib]\npath = \"../../extra/lib.rs\"\n");
    for files in [
        vec![("crates/a/build.rs", "fn main() {}\n")],
        vec![("crates/a/Cargo.toml", features.as_str())],
        vec![
            ("crates/a/Cargo.toml", outside.as_str()),
            ("extra/lib.rs", "pub fn f() {}\n"),
        ],
    ] {
        let (status, detail) = targets_row(&files, &["crates/a/Cargo.toml", "crates/a/build.rs"]);
        assert_eq!(status, Status::Fail, "{files:?}: {detail}");
    }
}

#[test]
fn a_package_whose_manifest_moved_is_never_overridden() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[
        (".gitignore", "target\nCargo.lock\n"),
        ("Cargo.toml", ROOT),
        ("crates/a/Cargo.toml", PKG),
        ("crates/a/src/lib.rs", "pub fn f() {}\n"),
        ("crates/a/tests/steer.rs", "#[test]\nfn t() {}\n"),
    ]);
    repo.git(&["mv", "crates/a", "crates/b"]);
    let older = PKG.replace("2024", "2021");
    let candidate = repo.commit(&[("crates/b/Cargo.toml", &older)]);
    let allowed = vec![
        "crates/a/Cargo.toml".to_string(),
        "crates/b/Cargo.toml".to_string(),
    ];
    let mut report = Report::default();
    xtask::gate::checks::targets::check_allowing(
        &mut report,
        &repo.path,
        &parent,
        &candidate,
        &allowed,
        &[],
    );
    let (_, status, detail) = report.rows.pop().unwrap();
    assert_eq!(status, Status::Fail, "{detail}");
    assert!(detail.contains("package manifest moved"), "{detail}");
}
