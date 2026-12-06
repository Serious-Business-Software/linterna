//! F-71: a commit that first merges a crate's tests adds `tests/suite/main.rs`. The new-test-file attribute rule
//! must accept the harness grammar's `#[path]` lines, which the `harness` row checks exactly, and must still refuse
//! anything else in that file.
mod support;
use support::TempRepo;
use xtask::protected_violations;

const ROOT: &str = "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"3\"\n";
const PLAIN: &str = "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
const MERGED: &str = "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\nautotests = false\n\n[[test]]\nname = \"a_tests\"\npath = \"tests/suite/main.rs\"\n";

fn parent(repo: &TempRepo) -> String {
    repo.commit(&[
        (".gitignore", "target\nCargo.lock\n"),
        ("Cargo.toml", ROOT),
        ("crates/a/Cargo.toml", PLAIN),
        ("crates/a/src/lib.rs", "pub fn f() -> i32 { 1 }\n"),
        (
            "crates/a/tests/one.rs",
            "#[test]\nfn one() { assert_eq!(a::f(), 1); }\n",
        ),
        (
            "crates/a/tests/two.rs",
            "#[test]\nfn two() { assert_eq!(a::f(), 1); }\n",
        ),
    ])
}

fn attribute_findings(found: &[String]) -> Vec<&String> {
    found
        .iter()
        .filter(|v| v.contains("attribute not allowed"))
        .collect()
}

#[test]
fn a_new_harness_in_the_exact_grammar_has_no_attribute_finding() {
    let repo = TempRepo::new();
    let parent = parent(&repo);
    let candidate = repo.commit(&[
        ("crates/a/Cargo.toml", MERGED),
        (
            "crates/a/tests/suite/main.rs",
            "// Merged tests.\n#[path = \"../one.rs\"]\nmod one;\n\n#[path = \"../two.rs\"]\nmod two;\n",
        ),
    ]);
    let found = protected_violations(&repo.path, &parent, &candidate).unwrap();
    assert!(attribute_findings(&found).is_empty(), "{found:?}");
}

#[test]
fn a_new_harness_with_any_other_attribute_is_still_refused() {
    let repo = TempRepo::new();
    let parent = parent(&repo);
    let candidate = repo.commit(&[
        ("crates/a/Cargo.toml", MERGED),
        (
            "crates/a/tests/suite/main.rs",
            // Split so this file's own lines never hold a `cfg` attribute.
            concat!(
                "#[path = \"../one.rs\"]\nmod one;\n#",
                "[cfg(any())]\n#[path = \"../two.rs\"]\nmod two;\n"
            ),
        ),
    ]);
    let found = protected_violations(&repo.path, &parent, &candidate).unwrap();
    assert!(!attribute_findings(&found).is_empty(), "{found:?}");
}

#[test]
fn a_path_attribute_outside_a_harness_is_still_refused() {
    let repo = TempRepo::new();
    let parent = parent(&repo);
    let candidate = repo.commit(&[(
        "crates/a/tests/three.rs",
        "#[path = \"../one.rs\"]\nmod one;\n",
    )]);
    let found = protected_violations(&repo.path, &parent, &candidate).unwrap();
    assert!(!attribute_findings(&found).is_empty(), "{found:?}");
}
