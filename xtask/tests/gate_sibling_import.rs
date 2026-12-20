//! GG-4: in a merged harness a top-level test file's `super` is the harness root, so `use super::query_probes::..`
//! reaches a sibling test module. That compiles in the full binary but not when red_green builds the file alone,
//! where it fails with E0432 only after a whole gate run. red_green now refuses such a path before it builds.
mod support;
use support::TempRepo;
use xtask::gate::checks::red_green::{RedFlags, check_flags};
use xtask::gate::checks::test_imports::sibling_imports;
use xtask::{Report, Status};

#[test]
fn a_super_path_at_the_top_of_a_test_file_is_flagged_with_its_line() {
    let text = "use super::query_probes::{probe, Limits};\n\n#[test]\nfn a() { super::helpers::make(); }\n";
    assert_eq!(
        sibling_imports(text),
        vec![
            (1, "super::query_probes".to_string()),
            (4, "super::helpers".to_string())
        ]
    );
    assert_eq!(
        sibling_imports("use super::*;\n"),
        vec![(1, "super::*".to_string())]
    );
    assert_eq!(
        sibling_imports("use super::{a::x, b};\n"),
        vec![(1, "super::{".to_string())]
    );
}

#[test]
fn super_inside_an_inline_module_of_the_file_is_fine_unless_it_climbs_out() {
    let inner = "fn helper() {}\nmod tests {\n    use super::*;\n    #[test]\n    fn a() { super::helper(); }\n}\n";
    assert!(sibling_imports(inner).is_empty());
    let out = "mod a {\n    mod b {\n        fn f() { super::super::g(); }\n    }\n    fn h() { super::super::other::x(); }\n}\n";
    assert_eq!(
        sibling_imports(out),
        vec![(5, "super::super::other".to_string())]
    );
}

#[test]
fn super_in_comments_and_strings_is_only_text() {
    let text = "// use super::other;\n/* super::x */\nconst T: &str = \"super::y\";\nconst R: &str = r#\"super::z\"#;\nfn superb() {}\n";
    assert!(sibling_imports(text).is_empty());
}

const ROOT: &str = "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"3\"\n";
const MANIFEST: &str = "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\nautotests = false\n\n[[test]]\nname = \"a_tests\"\npath = \"tests/suite/main.rs\"\n";

#[test]
fn red_green_refuses_a_new_test_file_that_imports_a_sibling_module() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[
        (".gitignore", "target\nCargo.lock\n"),
        ("Cargo.toml", ROOT),
        ("crates/a/Cargo.toml", MANIFEST),
        ("crates/a/src/lib.rs", "pub fn f() -> i32 { 1 }\n"),
        (
            "crates/a/tests/one.rs",
            "pub fn helper() -> i32 { 1 }\n#[test]\nfn one() { assert_eq!(a::f(), helper()); }\n",
        ),
        (
            "crates/a/tests/suite/main.rs",
            "#[path = \"../one.rs\"]\nmod one;\n",
        ),
    ]);
    let candidate = repo.commit(&[
        (
            "crates/a/src/lib.rs",
            "pub fn f() -> i32 { 1 }\npub fn g() -> i32 { 2 }\n",
        ),
        (
            "crates/a/tests/two.rs",
            "use super::one::helper;\n#[test]\nfn two() { assert_eq!(a::g(), helper() + 1); }\n",
        ),
        (
            "crates/a/tests/suite/main.rs",
            "#[path = \"../one.rs\"]\nmod one;\n#[path = \"../two.rs\"]\nmod two;\n",
        ),
    ]);
    let mut report = Report::default();
    check_flags(
        &mut report,
        &repo.path,
        &parent,
        &candidate,
        &RedFlags::default(),
        None,
    );
    let (_, status, detail) = &report.rows[0];
    assert_eq!(*status, Status::Fail, "{detail}");
    assert!(
        detail.starts_with("crates/a/tests/two.rs:1: super::one reaches a sibling test module"),
        "{detail}"
    );
    assert!(detail.contains("tests/support/mod.rs"), "{detail}");
}
