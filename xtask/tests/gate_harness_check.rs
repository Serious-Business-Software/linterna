//! F-68: the `harness` row accepts the merged test layout and rejects every way a test file can be hidden from it.
mod support;
use support::TempRepo;
use xtask::Report;
use xtask::Status;
use xtask::gate::checks::harness::{check, harness_violations, inspect};

const ROOT: &str = "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"3\"\n";

fn manifest(name: &str, autotests: bool, target: bool) -> String {
    let mut text =
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n");
    if !autotests {
        text.push_str("autotests = false\n");
    }
    if target {
        let binary = name.replace('-', "_");
        text.push_str(&format!(
            "\n[[test]]\nname = \"{binary}_tests\"\npath = \"tests/suite/main.rs\"\n"
        ));
    }
    text
}

fn harness(stems: &[&str]) -> String {
    stems
        .iter()
        .map(|s| format!("#[path = \"../{s}.rs\"]\nmod {s};\n"))
        .collect()
}

fn base(repo: &TempRepo, name: &str, autotests: bool, target: bool, stems: &[&str]) -> String {
    let mut files = vec![(".gitignore", "target\nCargo.lock\n"), ("Cargo.toml", ROOT)];
    let cargo = manifest(name, autotests, target);
    files.push(("crates/a/Cargo.toml", Box::leak(cargo.into_boxed_str())));
    files.push(("crates/a/src/lib.rs", "pub fn f() -> i32 { 1 }\n"));
    for stem in stems {
        files.push((
            Box::leak(format!("crates/a/tests/{stem}.rs").into_boxed_str()),
            Box::leak(
                format!("#[test]\nfn {stem}() {{ assert_eq!(a::f(), 1); }}\n").into_boxed_str(),
            ),
        ));
    }
    if target {
        files.push((
            "crates/a/tests/suite/main.rs",
            Box::leak(harness(stems).into_boxed_str()),
        ));
    }
    repo.commit(&files)
}

fn findings(repo: &TempRepo, candidate: &str) -> Vec<String> {
    harness_violations(&repo.path, candidate).unwrap()
}

#[test]
fn a_valid_harness_passes_and_names_its_crate() {
    let repo = TempRepo::new();
    let candidate = base(&repo, "a", false, true, &["one", "two"]);
    let found = findings(&repo, &candidate);
    assert!(found.is_empty(), "{found:?}");
    assert_eq!(inspect(&repo.path, &candidate).unwrap().harnesses, 1);
}

#[test]
fn no_harness_is_a_pass_with_no_harness() {
    let repo = TempRepo::new();
    let candidate = base(&repo, "a", true, false, &["one"]);
    let found = findings(&repo, &candidate);
    assert!(found.is_empty(), "{found:?}");
    let mut report = Report::default();
    check(&mut report, &repo.path, &candidate);
    let (name, status, detail) = report.rows.pop().unwrap();
    assert_eq!(name, "harness");
    assert_eq!(status, Status::Pass);
    assert_eq!(detail, "no harness");
}

#[test]
fn a_missing_listed_file_fails() {
    let repo = TempRepo::new();
    let parent = base(&repo, "a", false, true, &["one", "two"]);
    std::fs::remove_file(repo.path.join("crates/a/tests/two.rs")).unwrap();
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-q", "-m", "drop"]);
    let candidate = repo.git(&["rev-parse", "HEAD"]);
    let found = findings(&repo, &candidate);
    assert!(
        found
            .iter()
            .any(|f| f.contains("two") && f.contains("does not exist")),
        "{parent}: {found:?}"
    );
}

#[test]
fn a_top_level_file_the_harness_does_not_list_fails() {
    let repo = TempRepo::new();
    let parent = base(&repo, "a", false, true, &["one", "two"]);
    let candidate = repo.commit(&[(
        "crates/a/tests/three.rs",
        "#[test]\nfn three() { assert_eq!(a::f(), 1); }\n",
    )]);
    let found = findings(&repo, &candidate);
    assert!(
        found
            .iter()
            .any(|f| f.contains("three") && f.contains("not listed")),
        "{parent}: {found:?}"
    );
}

#[test]
fn an_extra_cfg_on_a_mod_line_fails() {
    let repo = TempRepo::new();
    let parent = base(&repo, "a", false, true, &["one", "two"]);
    let candidate = repo.commit(&[(
        "crates/a/tests/suite/main.rs",
        // Split so this test file itself does not add an attribute line the protected check refuses.
        concat!(
            "#[path = \"../one.rs\"]\n#[",
            "cfg(unix)]\nmod one;\n#[path = \"../two.rs\"]\nmod two;\n"
        ),
    )]);
    let found = findings(&repo, &candidate);
    assert!(!found.is_empty(), "{parent}: {found:?}");
}

#[test]
fn a_path_outside_the_stem_fails() {
    let repo = TempRepo::new();
    let parent = base(&repo, "a", false, true, &["one", "two"]);
    let candidate = repo.commit(&[(
        "crates/a/tests/suite/main.rs",
        "#[path = \"../one.rs\"]\nmod one;\n#[path = \"../other/two.rs\"]\nmod two;\n",
    )]);
    let found = findings(&repo, &candidate);
    assert!(!found.is_empty(), "{parent}: {found:?}");
}

#[test]
fn a_mismatched_stem_fails() {
    let repo = TempRepo::new();
    let parent = base(&repo, "a", false, true, &["one", "two"]);
    let candidate = repo.commit(&[(
        "crates/a/tests/suite/main.rs",
        "#[path = \"../one.rs\"]\nmod one;\n#[path = \"../one.rs\"]\nmod two;\n",
    )]);
    let found = findings(&repo, &candidate);
    assert!(!found.is_empty(), "{parent}: {found:?}");
}

#[test]
fn a_second_test_target_fails() {
    let repo = TempRepo::new();
    let parent = base(&repo, "a", false, true, &["one", "two"]);
    let mut cargo = manifest("a", false, true);
    cargo.push_str("\n[[test]]\nname = \"extra\"\npath = \"tests/two.rs\"\n");
    let candidate = repo.commit(&[("crates/a/Cargo.toml", &cargo)]);
    let found = findings(&repo, &candidate);
    assert!(
        found.iter().any(|f| f.contains("only test target")),
        "{parent}: {found:?}"
    );
}

#[test]
fn autotests_off_without_a_harness_fails() {
    let repo = TempRepo::new();
    let parent = base(&repo, "a", true, false, &["one"]);
    let candidate = repo.commit(&[("crates/a/Cargo.toml", &manifest("a", false, false))]);
    let found = findings(&repo, &candidate);
    assert!(
        found.iter().any(|f| f.contains("autotests = false")),
        "{parent}: {found:?}"
    );
}
