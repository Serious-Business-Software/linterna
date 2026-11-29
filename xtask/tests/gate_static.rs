mod support;

use std::path::PathBuf;
use support::TempRepo;
use xtask::gate::checks::static_checks::missing_workspace_lints;
use xtask::gate::checks::static_checks::{
    cfg_test_files, float_violations, missing_forbid_unsafe, unapproved_dependencies,
};

// Built from pieces so the protected check does not read these test strings as attributes.
const CFG: &str = concat!("#[cf", "g(test)]");

#[test]
fn float_tokens_and_literals_are_found_outside_comments_and_strings() {
    let src = "let a = 1.5;\n// 2.0\nlet s = \"3.0\";\nlet b: f32 = x;\nlet c = 10;";
    assert_eq!(float_violations(src), vec![1, 4]);
}

#[test]
fn more_float_shapes() {
    let src = "let a = 1e3;\nlet b = 2_0.5;\nlet c = 3f64;\nlet d = 0x1e5;\nlet e = t.0.1;\nlet g = 1..2;\n/* 4.5\n*/ let h = 1e-3;\nlet r = r#\"5.5\"#;\nlet i = 1.;\nlet j = 1.max(2);";
    assert_eq!(float_violations(src), vec![1, 2, 3, 8, 10]);
}

#[test]
fn crate_roots_without_forbid_unsafe_are_reported() {
    let repo = TempRepo::new();
    repo.commit(&[
        ("crates/a/src/lib.rs", "#![forbid(unsafe_code)]\n"),
        ("crates/b/src/lib.rs", "pub fn f() {}\n"),
        (
            "crates/c/src/main.rs",
            "#![ forbid ( unsafe_code ) ]\nfn main() {}\n",
        ),
        (
            "xtask/src/main.rs",
            "// #![forbid(unsafe_code)]\nfn main() {}\n",
        ),
    ]);
    let mut missing = missing_forbid_unsafe(&repo.path);
    missing.sort();
    assert_eq!(
        missing,
        vec![
            PathBuf::from("crates/b/src/lib.rs"),
            PathBuf::from("xtask/src/main.rs")
        ]
    );
}

#[test]
fn cfg_test_in_source_is_found_but_not_in_strings_comments_or_tests() {
    let repo = TempRepo::new();
    repo.commit(&[
        ("crates/a/src/lib.rs", "# [ cfg\n( test ) ]\nmod t {}\n"),
        (
            "crates/b/src/lib.rs",
            &format!("// {CFG}\nconst S: &str = \"{CFG}\";\n"),
        ),
        ("xtask/src/x.rs", &format!("{CFG}\nmod t {{}}\n")),
        ("crates/a/tests/t.rs", &format!("{CFG}\nmod t {{}}\n")),
    ]);
    let mut found = cfg_test_files(&repo.path);
    found.sort();
    assert_eq!(
        found,
        vec![
            PathBuf::from("crates/a/src/lib.rs"),
            PathBuf::from("xtask/src/x.rs")
        ]
    );
}

#[test]
fn only_approved_dependencies_pass() {
    let repo = TempRepo::new();
    repo.commit(&[
        ("Cargo.toml", "[workspace]\nmembers = [\"a\", \"b\"]\nresolver = \"3\"\n"),
        (
            "a/Cargo.toml",
            "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\nserde = \"1\"\nb = { path = \"../b\" }\n[dev-dependencies]\nproptest = \"1\"\n",
        ),
        ("a/src/lib.rs", ""),
        (
            "b/Cargo.toml",
            "[package]\nname = \"b\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\nrand = \"0.8\"\nproptest = \"1\"\n[build-dependencies]\ncc = \"1\"\n",
        ),
        ("b/src/lib.rs", ""),
    ]);
    let bad = unapproved_dependencies(&repo.path).unwrap();
    assert_eq!(bad.len(), 3, "{bad:?}");
    for name in ["rand", "proptest", "cc"] {
        assert!(bad.iter().any(|m| m.contains(name)), "{name}: {bad:?}");
    }
}

#[test]
fn git_and_outside_path_dependencies_are_rejected() {
    let repo = TempRepo::new();
    repo.commit(&[
        ("ws/Cargo.toml", "[workspace]\nmembers = [\"a\"]\nresolver = \"3\"\n"),
        (
            "ws/a/Cargo.toml",
            "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\nserde = { git = \"https://example.invalid/serde\" }\nouter = { path = \"../../outer\" }\n",
        ),
        ("ws/a/src/lib.rs", ""),
        ("outer/Cargo.toml", "[package]\nname = \"outer\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"),
        ("outer/src/lib.rs", ""),
    ]);
    let bad = unapproved_dependencies(&repo.path.join("ws")).unwrap();
    assert!(
        bad.iter().any(|m| m.contains("serde") && m.contains("git")),
        "{bad:?}"
    );
    assert!(
        bad.iter()
            .any(|m| m.contains("outer") && m.contains("outside")),
        "{bad:?}"
    );
}

#[test]
fn members_must_opt_in_to_workspace_lints() {
    let repo = TempRepo::new();
    let pkg = |name: &str, lints: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n{lints}")
    };
    repo.commit(&[
        ("Cargo.toml", "[workspace]\nmembers = [\"a\", \"b\"]\nresolver = \"3\"\n[workspace.lints.rust]\nunsafe_code = \"forbid\"\n"),
        ("a/Cargo.toml", &pkg("a", "[lints]\nworkspace = true\n")),
        ("a/src/lib.rs", ""),
        ("b/Cargo.toml", &pkg("b", "")),
        ("b/src/lib.rs", ""),
    ]);
    let bad = missing_workspace_lints(&repo.path).unwrap();
    assert_eq!(bad.len(), 1, "{bad:?}");
    assert!(bad[0].starts_with('b'), "{bad:?}");
}

const PKG: &str = "[package]\nname = \"NAME\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";

fn pkg(name: &str, rest: &str) -> String {
    PKG.replace("NAME", name) + rest
}

#[test]
fn a_registry_crate_named_like_a_member_is_rejected() {
    let repo = TempRepo::new();
    repo.commit(&[
        ("Cargo.toml", "[workspace]\nmembers = [\"a\", \"fixed\"]\nresolver = \"3\"\n"),
        ("a/Cargo.toml", &pkg("a", "[dependencies]\nfoo = { package = \"fixed\", version = \"1\" }\nfixed = { path = \"../fixed\" }\n")),
        ("a/src/lib.rs", ""),
        ("fixed/Cargo.toml", &pkg("fixed", "")),
        ("fixed/src/lib.rs", ""),
    ]);
    let bad = xtask::gate::checks::static_checks::unapproved_dependencies(&repo.path).unwrap();
    assert_eq!(bad.len(), 1, "{bad:?}");
    assert!(bad[0].contains("fixed"), "{bad:?}");
}

#[test]
fn commented_out_lints_do_not_count() {
    let repo = TempRepo::new();
    repo.commit(&[
        ("Cargo.toml", "[workspace]\nmembers = [\"a\"]\nresolver = \"3\"\n# [workspace.lints.rust]\n# unsafe_code = \"forbid\"\n"),
        ("a/Cargo.toml", &pkg("a", "[lints]\n# workspace = true\n")),
        ("a/src/lib.rs", ""),
    ]);
    let bad = xtask::gate::checks::static_checks::missing_workspace_lints(&repo.path).unwrap();
    assert_eq!(bad.len(), 2, "{bad:?}");
    assert!(bad.iter().any(|m| m.starts_with("Cargo.toml")), "{bad:?}");
}

#[test]
fn hex_constants_ending_in_f32_are_not_floats() {
    use xtask::gate::checks::static_checks::float_violations;
    assert!(float_violations("let a = 0x7f4a7f32;\nlet b = 0b1f64;").is_empty());
    assert_eq!(float_violations("let a = 1f32;"), vec![1]);
}
