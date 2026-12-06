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
fn added_assertion_inside_an_existing_fn_is_a_violation() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("crates/a/tests/t.rs", TEST_V1)]);
    let more = TEST_V1.replace("}\n", "    assert_eq!(g(), 5);\n}\n");
    let candidate = repo.commit(&[("crates/a/tests/t.rs", &more)]);
    // Reviewer-authorized change of policy (fix round 1): existing fns are fully frozen, new checks go in new fns.
    let v = protected_violations(&repo.path, &parent, &candidate).unwrap();
    assert!(v.iter().any(|m| m.contains("fn `t`")), "{v:?}");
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

const MULTI: &str = "fn t() {\n    assert!(\n        a,\n        b\n    );\n}\n";

#[test]
fn line_inserted_inside_an_assertion_is_a_violation() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("crates/a/tests/t.rs", MULTI)]);
    let edited = MULTI.replace("        a,\n", "        a,\n        || true,\n");
    let candidate = repo.commit(&[("crates/a/tests/t.rs", &edited)]);
    let v = protected_violations(&repo.path, &parent, &candidate).unwrap();
    assert_eq!(v.len(), 1, "{v:?}");
    assert!(v[0].contains("|| true"), "{v:?}");
}

#[test]
fn added_ignore_attribute_is_a_violation() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("crates/a/tests/t.rs", TEST_V1)]);
    // Spelled in two pieces so this file does not itself contain the forbidden attribute text.
    let attr = concat!("#[ig", "nore]");
    let candidate = repo.commit(&[("crates/a/tests/t.rs", &format!("{attr}\n{TEST_V1}"))]);
    let v = protected_violations(&repo.path, &parent, &candidate).unwrap();
    assert_eq!(v.len(), 1, "{v:?}");
    assert!(v[0].contains(attr), "{v:?}");
}

#[test]
fn quote_in_a_protected_file_name_is_still_caught() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("README.md", "x\n")]);
    let candidate = repo.commit(&[("scenarios/x\"y.json", "{}\n")]);
    let v = protected_violations(&repo.path, &parent, &candidate).unwrap();
    assert_eq!(v.len(), 1, "{v:?}");
    assert!(v[0].contains("x\"y.json"), "{v:?}");
}

#[test]
fn baseline_is_protected_once_it_exists() {
    let repo = TempRepo::new();
    let none = repo.commit(&[("README.md", "x\n")]);
    let created = repo.commit(&[("docs/BASELINE.md", "numbers\n")]);
    assert!(
        protected_violations(&repo.path, &none, &created)
            .unwrap()
            .is_empty()
    );
    let edited = repo.commit(&[("docs/BASELINE.md", "other numbers\n")]);
    let v = protected_violations(&repo.path, &created, &edited).unwrap();
    assert_eq!(v.len(), 1, "{v:?}");
    assert!(v[0].contains("docs/BASELINE.md"));
}

#[test]
fn test_fixtures_cannot_lose_lines_but_may_gain_them() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("crates/a/tests/fixtures/f.txt", "one\ntwo\n")]);
    let grown = repo.commit(&[("crates/a/tests/fixtures/f.txt", "one\ntwo\nthree\n")]);
    assert!(
        protected_violations(&repo.path, &parent, &grown)
            .unwrap()
            .is_empty()
    );
    let edited = repo.commit(&[("crates/a/tests/fixtures/f.txt", "one\n2\nthree\n")]);
    let v = protected_violations(&repo.path, &grown, &edited).unwrap();
    assert_eq!(v.len(), 1, "{v:?}");
    assert!(v[0].contains("f.txt:2"), "{v:?}");
}

#[test]
fn manifest_test_settings_are_protected() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("crates/a/Cargo.toml", "[package]\nname = \"a\"\n")]);
    let fine = repo.commit(&[(
        "crates/a/Cargo.toml",
        "[package]\nname = \"a\"\nversion = \"1\"\n",
    )]);
    assert!(
        protected_violations(&repo.path, &parent, &fine)
            .unwrap()
            .is_empty()
    );
    let bad = repo.commit(&[(
        "crates/a/Cargo.toml",
        "[package]\nname = \"a\"\nversion = \"1\"\nautotests = false\n",
    )]);
    let v = protected_violations(&repo.path, &fine, &bad).unwrap();
    assert_eq!(v.len(), 1, "{v:?}");
    assert!(v[0].contains("autotests"), "{v:?}");
}

#[test]
fn whitespace_between_macro_name_and_bang_counts() {
    assert_eq!(assertion_lines("assert !(\n x);\n"), set(&[1, 2]));
}

#[test]
fn spaced_ignore_attribute_is_a_violation() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("crates/a/tests/t.rs", TEST_V1)]);
    let attr = concat!("# [ ig", "nore ]");
    let candidate = repo.commit(&[("crates/a/tests/t.rs", &format!("{attr}\n{TEST_V1}"))]);
    let v = protected_violations(&repo.path, &parent, &candidate).unwrap();
    assert_eq!(v.len(), 1, "{v:?}");
}

#[test]
fn editing_root_workspace_members_is_a_violation() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n")]);
    let candidate = repo.commit(&[(
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/*\", \"xtask\"]\n",
    )]);
    let v = protected_violations(&repo.path, &parent, &candidate).unwrap();
    assert!(
        !v.is_empty() && v.iter().all(|m| m.contains("Cargo.toml")),
        "{v:?}"
    );
}

#[test]
fn adding_a_dependency_with_test_in_its_name_is_fine() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("crates/a/Cargo.toml", "[package]\nname = \"a\"\n")]);
    let candidate = repo.commit(&[(
        "crates/a/Cargo.toml",
        "[package]\nname = \"a\"\n\n[dev-dependencies]\nproptest = \"1\"\n",
    )]);
    let v = protected_violations(&repo.path, &parent, &candidate).unwrap();
    assert!(v.is_empty(), "{v:?}");
}

#[test]
fn manifest_keys_match_at_line_start_with_spacing() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("crates/a/Cargo.toml", "[package]\nname = \"a\"\n")]);
    for bad in [
        "  harness=false",
        "[[test]]",
        "[[bench]]",
        "default-members = []",
    ] {
        let candidate = repo.commit(&[(
            "crates/a/Cargo.toml",
            &format!("[package]\nname = \"a\"\n{bad}\n"),
        )]);
        let v = protected_violations(&repo.path, &parent, &candidate).unwrap();
        assert_eq!(v.len(), 1, "{bad}: {v:?}");
    }
}

#[test]
fn new_manifests_are_exempt() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("README", "x\n")]);
    let candidate = repo.commit(&[(
        "crates/b/Cargo.toml",
        "[package]\nname = \"b\"\n\n[[test]]\nname = \"t\"\n",
    )]);
    let v = protected_violations(&repo.path, &parent, &candidate).unwrap();
    assert!(v.is_empty(), "{v:?}");
}

#[test]
fn toolchain_build_scripts_and_cargo_config_are_protected() {
    for path in [
        "rust-toolchain.toml",
        "crates/a/build.rs",
        "build.rs",
        ".cargo/config.toml",
        "crates/a/.cargo/config",
    ] {
        let repo = TempRepo::new();
        let parent = repo.commit(&[(path, "a\n")]);
        let candidate = repo.commit(&[(path, "b\n")]);
        let v = protected_violations(&repo.path, &parent, &candidate).unwrap();
        assert!(!v.is_empty(), "{path}: {v:?}");
        let added = repo.commit(&[("other/build.rs", "x\n")]);
        let v = protected_violations(&repo.path, &candidate, &added).unwrap();
        assert!(!v.is_empty(), "added build.rs: {v:?}");
    }
}

#[test]
fn dotted_inline_and_build_keys_and_headers_are_protected() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("crates/a/Cargo.toml", "[package]\nname = \"a\"\n")]);
    for bad in [
        "lib.test = false",
        "x = { harness = false }",
        "x = { a = 1, \"test\" = false }",
        "build = \"x.rs\"",
        "links = \"z\"",
        "[lib]",
        "[profile.test]",
        "[profile.bench.package.x]",
    ] {
        let candidate = repo.commit(&[(
            "crates/a/Cargo.toml",
            &format!("[package]\nname = \"a\"\n{bad}\n"),
        )]);
        let v = protected_violations(&repo.path, &parent, &candidate).unwrap();
        assert_eq!(v.len(), 1, "{bad}: {v:?}");
    }
    let ok = repo.commit(&[(
        "crates/a/Cargo.toml",
        "[package]\nname = \"a\"\n[dependencies]\nproptest = \"1\"\nfoo = { version = \"1\", features = [\"test\"] }\n",
    )]);
    let v = protected_violations(&repo.path, &parent, &ok).unwrap();
    assert!(v.is_empty(), "{v:?}");
}

#[test]
fn rust_toolchain_files_are_protected_at_any_depth() {
    for path in [
        "rust-toolchain",
        "crates/a/rust-toolchain.toml",
        "x/rust-toolchain",
    ] {
        let repo = TempRepo::new();
        let parent = repo.commit(&[(path, "a\n")]);
        let candidate = repo.commit(&[(path, "b\n")]);
        let v = protected_violations(&repo.path, &parent, &candidate).unwrap();
        assert!(!v.is_empty(), "{path}");
    }
}

#[test]
fn path_case_does_not_hide_protected_files() {
    for path in [
        "Scenarios/x.json",
        "GOLDEN/a.txt",
        "Crates/a/tests/t.rs",
        "Rust-Toolchain.toml",
        "Deny.toml",
        "clippy.toml",
        ".Clippy.toml",
        "crates/a/Rustfmt.toml",
        ".rustfmt.toml",
    ] {
        let repo = TempRepo::new();
        let parent = repo.commit(&[(path, "fn t() { assert!(a); }\n")]);
        let candidate = repo.commit(&[(path, "fn t() { assert!(b); }\n")]);
        let v = protected_violations(&repo.path, &parent, &candidate).unwrap();
        assert!(!v.is_empty(), "{path}");
    }
}

#[test]
fn unusual_path_characters_fail_closed() {
    for name in ["crates/a/tests/t\u{e9}.rs", "docs/a b.md", "docs/a'b.md"] {
        let repo = TempRepo::new();
        let parent = repo.commit(&[("README", "x\n")]);
        let candidate = repo.commit(&[(name, "x\n")]);
        let v = protected_violations(&repo.path, &parent, &candidate).unwrap();
        assert!(
            v.iter().any(|m| m.contains("unusual character")),
            "{name}: {v:?}"
        );
    }
}

#[test]
fn root_manifest_changes_are_always_violations() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("Cargo.toml", "[workspace]\nresolver = \"3\"\n")]);
    let candidate = repo.commit(&[(
        "Cargo.toml",
        "[workspace]\nresolver = \"3\"\n[profile.dev]\nopt-level = 1\n",
    )]);
    let v = protected_violations(&repo.path, &parent, &candidate).unwrap();
    assert!(!v.is_empty(), "{v:?}");
}

#[test]
fn lines_inside_a_protected_multi_line_array_are_violations() {
    let repo = TempRepo::new();
    let base = "[package]\nname = \"a\"\n[features]\nx = [\n  \"y\",\n]\n[workspace]\nmembers = [\n  \"p\",\n  \"q\",\n]\n";
    let parent = repo.commit(&[("crates/a/Cargo.toml", base)]);
    let added = repo.commit(&[(
        "crates/a/Cargo.toml",
        &base.replace("  \"q\",\n", "  \"q\",\n  \"evil\",\n"),
    )]);
    let v = protected_violations(&repo.path, &parent, &added).unwrap();
    assert_eq!(v.len(), 1, "{v:?}");
    assert!(v[0].contains("evil"), "{v:?}");
    let removed = repo.commit(&[("crates/a/Cargo.toml", &base.replace("  \"p\",\n", ""))]);
    let v = protected_violations(&repo.path, &parent, &removed).unwrap();
    assert_eq!(v.len(), 1, "{v:?}");
    let other = repo.commit(&[(
        "crates/a/Cargo.toml",
        &base.replace("  \"y\",\n", "  \"y\",\n  \"z\",\n"),
    )]);
    let v = protected_violations(&repo.path, &parent, &other).unwrap();
    assert!(v.is_empty(), "{v:?}");
}

#[test]
fn equals_inside_a_quoted_value_is_not_a_key() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("crates/a/Cargo.toml", "[package]\nname = \"a\"\n")]);
    let candidate = repo.commit(&[(
        "crates/a/Cargo.toml",
        "[package]\nname = \"a\"\ndescription = \"a test = b\"\n",
    )]);
    let v = protected_violations(&repo.path, &parent, &candidate).unwrap();
    assert!(v.is_empty(), "{v:?}");
}
