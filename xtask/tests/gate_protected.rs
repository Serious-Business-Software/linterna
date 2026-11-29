mod support;

use std::collections::BTreeSet;
use support::TempRepo;
use xtask::{assertion_lines, protected_violations};

fn set(lines: &[usize]) -> BTreeSet<usize> {
    lines.iter().copied().collect()
}

const TEST_V1: &str = "fn t() {\n    assert_eq!(f(), 3);\n}\n";

#[test]
fn multi_line_assertion_with_bracket_in_string() {
    let text = "assert_eq!(a,\n \"x)\" ,\n b);\nlet y = 1;\n";
    assert_eq!(assertion_lines(text), set(&[1, 2, 3]));
}

#[test]
fn comment_is_not_an_assertion() {
    assert_eq!(assertion_lines("// assert!(x)\nlet y = 1;\n"), set(&[]));
}

#[test]
fn skips_raw_strings_chars_and_lifetimes() {
    let text = "prop_assert!(r#\"a)\"# == s, '(', b')');\nfn f<'a>() {}\npanic!(\"{}\", x)\n";
    assert_eq!(assertion_lines(text), set(&[1, 3]));
}

#[test]
fn unclosed_call_protects_the_rest() {
    assert_eq!(assertion_lines("a\nassert!(x,\nb\nc\n"), set(&[2, 3, 4, 5]));
}

#[test]
fn edited_assertion_is_a_violation() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("crates/a/tests/t.rs", TEST_V1)]);
    let candidate = repo.commit(&[("crates/a/tests/t.rs", &TEST_V1.replace("3", "4"))]);
    let v = protected_violations(&repo.path, &parent, &candidate).unwrap();
    assert_eq!(v.len(), 1, "{v:?}");
    assert!(v[0].contains("crates/a/tests/t.rs:2"), "{v:?}");
}

#[test]
fn added_assertion_is_fine() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("crates/a/tests/t.rs", TEST_V1)]);
    let more = TEST_V1.replace("}\n", "    assert_eq!(g(), 5);\n}\n");
    let candidate = repo.commit(&[("crates/a/tests/t.rs", &more)]);
    assert!(
        protected_violations(&repo.path, &parent, &candidate)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn protected_paths_are_violations() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("README.md", "x\n")]);
    let candidate = repo.commit(&[("scenarios/x.json", "{}\n")]);
    let v = protected_violations(&repo.path, &parent, &candidate).unwrap();
    assert_eq!(v.len(), 1, "{v:?}");
    assert!(v[0].contains("scenarios/x.json"));
}

#[test]
fn xtask_is_frozen_only_once_baseline_says_so() {
    let repo = TempRepo::new();
    let base = repo.commit(&[("xtask/src/a.rs", "// a\n")]);
    let open = repo.commit(&[("xtask/src/a.rs", "// b\n")]);
    assert!(
        protected_violations(&repo.path, &base, &open)
            .unwrap()
            .is_empty()
    );
    let frozen = repo.commit(&[("docs/BASELINE.md", "xtask frozen at abc123\n")]);
    let edit = repo.commit(&[("xtask/src/a.rs", "// c\n")]);
    let v = protected_violations(&repo.path, &frozen, &edit).unwrap();
    assert_eq!(v.len(), 1, "{v:?}");
    assert!(v[0].contains("xtask/src/a.rs"));
}
