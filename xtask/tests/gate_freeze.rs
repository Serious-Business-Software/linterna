mod support;
use support::TempRepo;
use xtask::gate::checks::freeze::violations;
use xtask::protected_violations;

// Spelled in pieces so this file does not itself contain the attribute text the protected check looks for.
const IGNORE: &str = concat!("#[ig", "nore");
const INNER_CFG_ATTR: &str = concat!("#![cfg", "_attr(");

const PARENT: &str = "fn helper() -> u32 { 3 }\n\n#[test]\nfn first() {\n    assert_eq!(helper(), 3);\n}\n\n#[test]\nfn second() {\n    let x = helper();\n    assert!(x > 1);\n}\n";

fn through_git(candidate: &str) -> Vec<String> {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("crates/a/tests/t.rs", PARENT)]);
    let candidate = repo.commit(&[("crates/a/tests/t.rs", candidate)]);
    protected_violations(&repo.path, &parent, &candidate).unwrap()
}

fn assert_caught(candidate: &str, word: &str) {
    let found = violations(PARENT, candidate);
    assert!(found.iter().any(|v| v.contains(word)), "{word}: {found:?}");
    let found = through_git(candidate);
    assert!(found.iter().any(|v| v.contains(word)), "{word}: {found:?}");
}

#[test]
fn wrapping_a_test_in_a_block_comment_is_caught() {
    let wrapped = PARENT
        .replace("#[test]\nfn second", "/*\n#[test]\nfn second")
        .replace("assert!(x > 1);\n}\n", "assert!(x > 1);\n}\n*/\n");
    assert_caught(&wrapped, "`second`");
}

#[test]
fn an_early_return_added_to_a_test_body_is_caught() {
    let early = PARENT.replace(
        "    let x = helper();\n",
        "    if std::hint::black_box(true) { return; }\n    let x = helper();\n",
    );
    assert_caught(&early, "`second`");
}

#[test]
fn shadowing_an_assertion_macro_is_caught() {
    let shadow = format!("macro_rules! assert_eq {{ ($($t:tt)*) => {{}}; }}\n{PARENT}");
    assert_caught(&shadow, "macro_rules");
    let renamed = format!("macro_rules! tame {{ ($($t:tt)*) => {{}}; }}\n{PARENT}");
    assert_caught(&renamed, "macro_rules");
    assert_caught(&format!("use std::assert_eq as aq;\n{PARENT}"), "rename");
    assert_caught(
        &format!("{PARENT}\n#[test]\nfn third() {{ r#assert_eq!(1, 2); }}\n"),
        "r#",
    );
    let in_a_string = format!(
        "{PARENT}\n#[test]\nfn third() {{ let s = \"macro_rules! x use a as b r#a\"; assert!(!s.is_empty()); }}\n"
    );
    assert!(violations(PARENT, &in_a_string).is_empty());
}

#[test]
fn an_ignore_attribute_split_around_a_comment_is_caught() {
    let split = PARENT.replace(
        "#[test]\nfn first",
        "#[ // keep\n ignore\n]\n#[test]\nfn first",
    );
    assert_caught(&split, IGNORE);
}

#[test]
fn a_removed_test_attribute_is_caught() {
    let demoted = PARENT.replace("#[test]\nfn first", "fn first");
    let found = violations(PARENT, &demoted);
    assert!(found.iter().any(|v| v.contains("`first`")), "{found:?}");
    assert!(!through_git(&demoted).is_empty());
}

#[test]
fn appending_a_new_test_and_reformatting_comments_are_fine() {
    let more = format!("{PARENT}\n#[test]\nfn third() {{\n    assert_eq!(helper(), 3);\n}}\n");
    assert!(violations(PARENT, &more).is_empty());
    let spaced = PARENT.replace("assert!(x > 1);", "assert!( x   > 1 ); // same");
    assert!(violations(PARENT, &spaced).is_empty());
    // F-41 rule 1 (reviewer-authorized policy reversal): appending to an existing test file is now a violation.
    let found = through_git(&more);
    assert!(
        found
            .iter()
            .any(|v| v.contains("existing test files are immutable")),
        "{found:?}"
    );
}

#[test]
fn string_contents_are_part_of_a_frozen_body() {
    let parent = "#[test]\nfn s() {\n    let s = \"a b\";\n    check(s);\n}\n";
    let edited = parent.replace("\"a b\"", "\"a  b\"");
    assert!(!violations(parent, &edited).is_empty());
}

#[test]
fn wrapping_an_unchanged_test_in_a_new_scope_is_caught() {
    let wrap = |open: &str| {
        PARENT
            .replace("#[test]\nfn second", &format!("{open}\n#[test]\nfn second"))
            .replace("assert!(x > 1);\n}\n", "assert!(x > 1);\n}\n}\n")
    };
    for open in ["mod wrapped {", "m! {", "{", "fn evil() {", "mod tests {"] {
        assert_caught(&wrap(open), "re-nested");
    }
    let moved = "mod a {\n#[test]\nfn t() { assert_eq!(1, 1); }\n}\nmod b {}\n";
    let other = "mod a {}\nmod b {\n#[test]\nfn t() { assert_eq!(1, 1); }\n}\n";
    assert!(!violations(moved, other).is_empty());
    assert!(violations(moved, moved).is_empty());
}

#[test]
fn an_inner_cfg_attr_is_counted_like_the_other_attributes() {
    let inner = format!("{INNER_CFG_ATTR}all(), allow(unused))]\n{PARENT}");
    assert_caught(&inner, INNER_CFG_ATTR);
}

#[test]
fn changing_a_helper_in_a_support_module_to_return_early_is_caught() {
    let support = "pub fn helper() -> u32 {\n    let v = compute();\n    v + 1\n}\n\npub fn compute() -> u32 { 2 }\n";
    let early = support.replace(
        "    let v = compute();\n",
        "    if std::hint::black_box(true) { return 3; }\n    let v = compute();\n",
    );
    let found = violations(support, &early);
    assert!(found.iter().any(|v| v.contains("`helper`")), "{found:?}");
    let repo = TempRepo::new();
    let parent = repo.commit(&[("crates/a/tests/support/mod.rs", support)]);
    let candidate = repo.commit(&[("crates/a/tests/support/mod.rs", &early)]);
    let found = protected_violations(&repo.path, &parent, &candidate).unwrap();
    assert!(found.iter().any(|v| v.contains("`helper`")), "{found:?}");
    let more = format!("{support}\npub fn extra() -> u32 {{ 5 }}\n");
    assert!(violations(support, &more).is_empty());
    let reformatted = support.replace("{ 2 }", "{\n    2\n}");
    assert!(violations(support, &reformatted).is_empty());
}

#[test]
fn no_assertion_or_statement_may_be_added_to_an_existing_fn() {
    for added in [
        "assert_eq!(x, 3);",
        "assert!(std::mem::replace(&mut world, good_world()).tick() >= 0);",
        "let y = 1;",
    ] {
        let more = PARENT.replace(
            "    assert!(x > 1);\n",
            &format!("    assert!(x > 1);\n    {added}\n"),
        );
        let found = violations(PARENT, &more);
        assert!(
            found.iter().any(|v| v.contains("`second`")),
            "{added}: {found:?}"
        );
    }
}

#[test]
fn an_array_typed_signature_does_not_end_the_frozen_item_early() {
    let parent = "fn key() -> [u8; 4] {\n    [1, 2, 3, 4]\n}\nfn world(c: u32, size: [u32; 2]) -> World {\n    build(c, size)\n}\nfn gen_ok<T: Into<Vec<u8>>>(t: T) -> Vec<u8> {\n    t.into()\n}\n";
    for edited in [
        parent.replace("[1, 2, 3, 4]", "[0, 0, 0, 0]"),
        parent.replace(
            "    build(c, size)\n",
            "    if std::hint::black_box(true) { return stub(); }\n    build(c, size)\n",
        ),
        parent.replace("    t.into()\n", "    Vec::new()\n"),
    ] {
        let found = violations(parent, &edited);
        assert!(!found.is_empty(), "{edited}");
    }
    assert!(
        violations(
            parent,
            &format!("{parent}fn extra() -> [u8; 1] {{ [1] }}\n")
        )
        .is_empty()
    );
}

#[test]
fn renames_to_underscore_and_raw_keyword_idents_are_fine() {
    let more = format!(
        "use std::fmt::Write as _;\n{PARENT}\n#[test]\nfn third() {{ let r#gen = 1; let r#type = r#gen; assert!(r#type > 0); }}\n"
    );
    assert!(
        violations(PARENT, &more).is_empty(),
        "{:?}",
        violations(PARENT, &more)
    );
}

#[test]
fn only_renames_involving_an_assertion_macro_are_flagged() {
    let plain = format!("use app::gfx::pick_present_mode as pick;\n{PARENT}");
    assert!(violations(PARENT, &plain).is_empty());
    for hazard in [
        "use helpers::my_assert as assert_eq;",
        "use std::assert_eq as aq;",
        "use std::{fmt, assert_ne as check};",
    ] {
        let renamed = format!("{hazard}\n{PARENT}");
        assert!(!violations(PARENT, &renamed).is_empty(), "{hazard}");
    }
}

#[test]
fn the_freeze_runs_even_when_a_line_rule_already_fired() {
    let edited = PARENT
        .replace("assert_eq!(helper(), 3);", "assert_eq!(helper(), 4);")
        .replace(
            "    let x = helper();\n",
            "    if std::hint::black_box(true) { return; }\n    let x = helper();\n",
        );
    let found = through_git(&edited);
    assert!(
        found.iter().any(|v| v.contains("line removed or edited")),
        "{found:?}"
    );
    assert!(found.iter().any(|v| v.contains("fn `second`")), "{found:?}");
}
