mod support;
use support::TempRepo;
use xtask::protected_violations;

const LIB: &str = "pub fn a() -> u32 {\n    1\n}\n";

/// Violations after changing `path` from `LIB` to `candidate`.
fn edit(path: &str, candidate: &str) -> Vec<String> {
    let repo = TempRepo::new();
    let parent = repo.commit(&[(path, LIB)]);
    let candidate = repo.commit(&[(path, candidate)]);
    protected_violations(&repo.path, &parent, &candidate).unwrap()
}

fn caught(path: &str, candidate: &str, word: &str) {
    let found = edit(path, candidate);
    assert!(found.iter().any(|v| v.contains(word)), "{word}: {found:?}");
}

#[test]
fn a_new_assertion_named_macro_in_source_is_a_violation() {
    let shadow = format!("{LIB}macro_rules! assert_eq {{\n    ($($t:tt)*) => {{}};\n}}\n");
    caught("crates/x/src/lib.rs", &shadow, "assert_eq");
    caught("xtask/src/lib.rs", &shadow, "assert_eq");
    let spaced = format!("{LIB}macro_rules ! test {{ () => {{}} }}\n");
    caught("crates/x/src/lib.rs", &spaced, "test");
    let raw = format!("{LIB}macro_rules! r#should_panic {{ () => {{}} }}\n");
    caught("crates/x/src/lib.rs", &raw, "should_panic");
}

#[test]
fn an_exported_assertion_macro_is_a_violation() {
    let exported =
        format!("{LIB}#[macro_export]\nmacro_rules! assert {{\n    ($e:expr) => {{}};\n}}\n");
    caught("crates/x/src/lib.rs", &exported, "assert");
}

#[test]
fn a_new_file_counts_too() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("crates/x/src/lib.rs", LIB)]);
    let candidate = repo.commit(&[(
        "crates/x/src/m.rs",
        "macro_rules! debug_assert { ($e:expr) => {}; }\n",
    )]);
    let found = protected_violations(&repo.path, &parent, &candidate).unwrap();
    assert!(
        found.iter().any(|v| v.contains("debug_assert")),
        "{found:?}"
    );
}

#[test]
fn comments_strings_and_unchanged_counts_are_fine() {
    let quoted = format!(
        "{LIB}// macro_rules! assert_eq\npub const S: &str = \"macro_rules! assert {{}}\";\n"
    );
    assert!(edit("crates/x/src/lib.rs", &quoted).is_empty());
    let repo = TempRepo::new();
    let old = format!("{LIB}macro_rules! panic {{ () => {{}} }}\n");
    let parent = repo.commit(&[("crates/x/src/lib.rs", &old)]);
    let candidate = repo.commit(&[("crates/x/src/lib.rs", &old.replace("1\n", "2\n"))]);
    let found = protected_violations(&repo.path, &parent, &candidate).unwrap();
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_raw_c_string_cannot_hide_a_macro() {
    let hidden = format!(
        "{LIB}pub const C: &core::ffi::CStr = cr#\"\"\"#;\nmacro_rules! assert {{ () => {{}} }}\npub const D: &str = \"\";\n"
    );
    caught("crates/x/src/lib.rs", &hidden, "assert");
    let plain = format!(
        "{LIB}pub const C: &core::ffi::CStr = c\"\\\"\";\nmacro_rules! assert_ne {{ () => {{}} }}\npub const D: &str = \"\";\n"
    );
    caught("crates/x/src/lib.rs", &plain, "assert_ne");
}

#[test]
fn an_unknown_literal_prefix_or_unterminated_literal_fails_closed() {
    for bad in [
        "pub const S: &str = z\"x\";\n",
        "pub const S: &str = q#\"x\"#;\n",
        "pub const S: &str = \"open\n",
        "/* open\n",
        "pub const S: &str = r#\"open\n",
    ] {
        caught(
            "crates/x/src/lib.rs",
            &format!("{LIB}{bad}"),
            "cannot be checked",
        );
    }
}

#[test]
fn a_macro_with_a_generated_name_is_a_violation() {
    let maker = format!(
        "{LIB}macro_rules! make {{\n    ($n:ident) => {{\n        macro_rules! $n {{ () => {{}} }}\n    }};\n}}\n"
    );
    caught("crates/x/src/lib.rs", &maker, "generated");
}

#[test]
fn renaming_an_import_to_a_guarded_name_is_a_violation_in_any_source_file() {
    for rename in [
        "pub use crate::tame as assert_eq;",
        "use crate::tame as debug_assert;",
        "pub(crate) use crate::{a, tame as r#panic};",
        "use crate::tame as\n    test;",
    ] {
        caught("crates/x/src/lib.rs", &format!("{LIB}{rename}\n"), "as ");
        caught("xtask/src/m.rs", &format!("{LIB}{rename}\n"), "as ");
    }
    for fine in [
        "use std::fmt::Write as _;",
        "use crate::assert_eq_helper as check;",
        "pub fn n(x: u8) -> u32 { x as u32 }",
    ] {
        let found = edit("crates/x/src/lib.rs", &format!("{LIB}{fine}\n"));
        assert!(found.is_empty(), "{fine}: {found:?}");
    }
}

#[test]
fn char_literals_follow_the_real_grammar() {
    let long = format!(
        "{LIB}pub const C: char = '\\u{{0000000000000041}}';\npub const D: char = '\\'';\n"
    );
    assert!(edit("crates/x/src/lib.rs", &long).is_empty());
    for bad in [
        "pub const C: char = '\\u{41;\n",
        "pub const C: char = '\\u{41};\n",
        "pub const C: char = '\\n;\n",
    ] {
        caught(
            "crates/x/src/lib.rs",
            &format!("{LIB}{bad}"),
            "cannot be checked",
        );
    }
}

#[test]
fn any_new_macro_anywhere_needs_a_reviewer() {
    let tame = format!("{LIB}macro_rules! tame {{ () => {{}} }}\n");
    for path in [
        "crates/x/src/lib.rs",
        "xtask/src/m.rs",
        "crates/x/tests/t.rs",
    ] {
        caught(path, &tame, "--allow-protected-edits");
    }
}

/// The protected row for adding `extra` to `crates/x/src/lib.rs` with that path named by the reviewer.
fn overridden(extra: &str) -> (xtask::Status, String) {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("crates/x/src/lib.rs", LIB)]);
    let candidate = repo.commit(&[("crates/x/src/lib.rs", &format!("{LIB}{extra}\n"))]);
    let mut report = xtask::Report::default();
    let allowed = vec!["crates/x/src/lib.rs".to_string()];
    xtask::gate::checks::protected::check_allowing(
        &mut report,
        &repo.path,
        &parent,
        &candidate,
        &allowed,
    );
    let (_, status, detail) = report.rows.pop().unwrap();
    (status, detail)
}

#[test]
fn guarded_names_generated_names_and_renames_fail_even_with_the_override() {
    for never in [
        "macro_rules! assert_eq { ($($t:tt)*) => {}; }",
        "macro_rules! make { ($n:ident) => { macro_rules! $n { () => {} } }; }",
        "pub use crate::tame as assert;",
        "use std::assert_eq as aq;",
        "pub use core::panic as p;",
    ] {
        let (status, detail) = overridden(never);
        assert_eq!(status, xtask::Status::Fail, "{never}: {detail}");
    }
    let (status, detail) = overridden("macro_rules! tame { () => {} }");
    assert_eq!(status, xtask::Status::Pass, "{detail}");
}

#[test]
fn generated_renames_and_non_identifier_macro_names_are_never_overridden() {
    for never in [
        "macro_rules! m { ($n:ident) => { use crate::tame as $n; }; }",
        "macro_rules! m { ($n:ident) => { pub use crate::tame as\n $n; }; }",
        "macro_rules! [a] { () => {} }",
        "macro_rules! <a> { () => {} }",
    ] {
        let (status, detail) = overridden(never);
        assert_eq!(status, xtask::Status::Fail, "{never}: {detail}");
        assert!(detail.contains("(no override)"), "{never}: {detail}");
    }
}

/// Violations for changing `crates/x/src/lib.rs` from `parent` to `candidate`.
fn between(parent: &str, candidate: &str) -> Vec<String> {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("crates/x/src/lib.rs", parent)]);
    let candidate = repo.commit(&[("crates/x/src/lib.rs", candidate)]);
    protected_violations(&repo.path, &parent, &candidate).unwrap()
}

#[test]
fn a_changed_or_removed_macro_needs_a_reviewer() {
    let old = format!("{LIB}macro_rules! tame {{ () => {{ 1 }}; }}\n");
    let changed = between(&old, &old.replace("{ 1 }", "{ 2 }"));
    assert!(
        changed
            .iter()
            .any(|v| v.contains("tame") && v.contains("--allow-protected-edits")),
        "{changed:?}"
    );
    let removed = between(&old, LIB);
    assert!(removed.iter().any(|v| v.contains("tame")), "{removed:?}");
    let respaced = between(&old, &old.replace("{ 1 }", "{1}"));
    assert!(respaced.is_empty(), "{respaced:?}");
}

#[test]
fn invocations_bare_macro_rules_and_guarded_imports_are_never_overridden() {
    for never in [
        "macro_rules! m { ($n:ident) => { $n!(); }; }",
        "pub use core::macro_rules as mr;",
        "use std::assert;",
        "use crate::{tame, assert_eq};",
        "use self::panic;",
        "pub use crate::x::{y::{test}};",
    ] {
        let (status, detail) = overridden(never);
        assert_eq!(status, xtask::Status::Fail, "{never}: {detail}");
        assert!(detail.contains("(no override)"), "{never}: {detail}");
    }
}

#[test]
fn macro_use_and_extern_crate_need_a_reviewer() {
    for reviewed in [
        "#[macro_use]\nextern crate core as c;",
        "extern crate alloc;",
    ] {
        let found = edit("crates/x/src/lib.rs", &format!("{LIB}{reviewed}\n"));
        assert!(!found.is_empty(), "{reviewed}");
        let (status, detail) = overridden(reviewed);
        assert_eq!(status, xtask::Status::Pass, "{reviewed}: {detail}");
    }
    let glob = edit("crates/x/src/lib.rs", &format!("{LIB}use super::*;\n"));
    assert!(glob.is_empty(), "{glob:?}");
}

#[test]
fn a_file_the_lexer_cannot_read_is_never_overridden() {
    for unreadable in [
        "macro_rules! assert_eq { () => {} }\npub const S: &str = z\"x\";",
        "macro_rules! assert { () => {} }\n/* open",
    ] {
        let (status, detail) = overridden(unreadable);
        assert_eq!(status, xtask::Status::Fail, "{unreadable}: {detail}");
        assert!(detail.contains("(no override)"), "{unreadable}: {detail}");
    }
}

#[test]
fn editing_only_a_literal_inside_a_macro_body_needs_a_reviewer() {
    // The reviewer's probe: only the string inside the macro body changes. The attribute is spelled in pieces so this
    // file does not itself contain the text the older line check looks for.
    let attr = concat!("#[cfg", "_attr(target_os = \"plan9\", ignore)]");
    let old = format!("{LIB}macro_rules! tame {{ () => {{ {attr} fn t() {{}} }}; }}\n");
    let found = between(&old, &old.replace("plan9", "macos"));
    assert!(found.iter().any(|v| v.contains("tame")), "{found:?}");
    for (from, to) in [("r#\"a\"#", "r#\"b\"#"), ("b'a'", "b'b'"), ("'x'", "'y'")] {
        let old = format!("{LIB}macro_rules! tame {{ () => {{ {from} }}; }}\n");
        let found = between(&old, &old.replace(from, to));
        assert!(
            found.iter().any(|v| v.contains("tame")),
            "{from}: {found:?}"
        );
    }
}
