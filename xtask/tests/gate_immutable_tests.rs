mod support;
use support::TempRepo;
use xtask::protected_violations;

const OLD: &str = "#[test]\nfn old() {\n    assert_eq!(1 + 1, 2);\n}\n";
const IMMUTABLE: &str = "existing test files are immutable; add new tests in a new file, or fold the change into the unmerged commit that introduced the file, or a reviewer may authorize it with --allow-protected-edits";

/// Violations between a parent holding `files` and a candidate made by `change` on top of it.
fn after(files: &[(&str, &str)], change: impl FnOnce(&TempRepo) -> String) -> Vec<String> {
    let repo = TempRepo::new();
    let parent = repo.commit(files);
    let candidate = change(&repo);
    protected_violations(&repo.path, &parent, &candidate).unwrap()
}

fn rewrite(path: &'static str, text: String) -> impl FnOnce(&TempRepo) -> String {
    move |repo: &TempRepo| repo.commit(&[(path, &text)])
}

fn names_file(found: &[String], path: &str) {
    let hit = found
        .iter()
        .any(|v| v.contains(path) && v.contains(IMMUTABLE));
    assert!(hit, "{path}: {found:?}");
}

#[test]
fn changing_one_byte_or_appending_a_line_to_an_existing_test_file_fails() {
    for path in [
        "crates/a/tests/t.rs",
        "xtask/tests/t.rs",
        "xtask/tests/support/mod.rs",
        "crates/a/tests/sub/deep.rs",
    ] {
        let found = after(&[(path, OLD)], rewrite(path, OLD.replace("2);", "3);")));
        names_file(&found, path);
        let more = format!("{OLD}\n#[test]\nfn new() {{\n    assert!(true);\n}}\n");
        names_file(&after(&[(path, OLD)], rewrite(path, more)), path);
    }
}

#[test]
fn deleting_or_renaming_an_existing_test_file_fails() {
    let path = "crates/a/tests/t.rs";
    let deleted = after(&[(path, OLD), ("README", "x\n")], |repo| {
        repo.git(&["rm", "-q", path]);
        repo.commit(&[])
    });
    names_file(&deleted, path);
    let renamed = after(&[(path, OLD)], |repo| {
        repo.git(&["mv", path, "crates/a/tests/u.rs"]);
        repo.commit(&[])
    });
    names_file(&renamed, path);
}

#[test]
fn a_new_test_file_and_a_crlf_only_change_pass() {
    let path = "crates/a/tests/t.rs";
    let added = after(
        &[(path, OLD)],
        rewrite("crates/a/tests/n.rs", OLD.to_string()),
    );
    assert!(added.is_empty(), "{added:?}");
    let crlf = after(&[(path, OLD)], rewrite(path, OLD.replace('\n', "\r\n")));
    assert!(crlf.is_empty(), "{crlf:?}");
}

/// Violations for adding `crates/a/tests/n.rs` with `text`.
fn new_file(text: &str) -> Vec<String> {
    after(
        &[("README", "x\n")],
        rewrite("crates/a/tests/n.rs", text.to_string()),
    )
}

#[test]
fn a_new_test_file_may_use_only_the_allowed_attributes() {
    let fine = "#![allow(unused)]\n//! Docs.\n\n/// A helper.\n#[derive(Debug, Clone)]\n#[allow(dead_code)]\nstruct S(#[allow(unused)] u8);\n\n#[doc = \"x\"]\n#[test]\n#[should_panic(expected = \"boom\")]\nfn boom() {\n    let r#type = 1;\n    panic!(\"boom {}\", r#type);\n}\n";
    let found = new_file(fine);
    assert!(found.is_empty(), "{found:?}");
    for bad in [
        concat!("#[ig", "nore]"),
        "#[path = \"x\"]",
        "#[macro_use]",
        concat!("#[cf", "g(test)]"),
        "#[should_panic]",
        "#[ should_panic ( reason = \"x\" ) ]",
        "#[std::prelude::rust_2024::test]",
        "#[r#test]",
        concat!("#[cf", "g_attr(all(), ignore)]"),
        concat!("#![cf", "g(any())]"),
        "#![forbid(unsafe_code)]",
        "# [ // split\n ignore ]",
    ] {
        let found = new_file(&format!("{bad}\n#[test]\nfn t() {{}}\n"));
        assert!(
            found
                .iter()
                .any(|v| v.contains("crates/a/tests/n.rs") && v.contains("not allowed")),
            "{bad}: {found:?}"
        );
    }
}

#[test]
fn serde_helpers_and_proptest_config_from_merged_tests_are_allowed() {
    let merged = "#[derive(serde::Deserialize)]\nstruct W(#[serde(with = \"m\")] u8);\nproptest! {\n    #![proptest_config(ProptestConfig::with_cases(256))]\n    #[test]\n    fn p(x in 0..3u8) { prop_assert!(x < 3); }\n}\n";
    let found = new_file(merged);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_new_test_file_that_cannot_be_lexed_fails_closed() {
    let found = new_file("#[test]\nfn t() { let s = q\"x\"; }\n");
    assert!(
        found.iter().any(|v| v.contains("cannot be checked")),
        "{found:?}"
    );
}

#[test]
fn a_new_test_file_may_not_define_macros() {
    for emitter in [
        "macro_rules! hide {\n    ($a:tt) => {\n        #$a\n        #[test]\n        fn t() {}\n    };\n}\nhide!([ignore]);\n",
        concat!(
            "macro_rules! hide {\n    ($m:tt $b:tt) => {\n        $m $b\n        #[test]\n        fn t() {}\n    };\n}\nhide!(# [ig",
            "nore]);\n"
        ),
        "macro_rules ! tame { () => {} }\n",
    ] {
        let found = new_file(emitter);
        assert!(
            found.iter().any(|v| v.contains("macro_rules")),
            "{emitter}: {found:?}"
        );
    }
}

// Spelled in pieces so this file does not itself contain the attribute text the older line check looks for.
const IGNORE: &str = concat!("#[ig", "nore]");

#[test]
fn the_older_line_check_still_runs_on_new_test_files() {
    let found = new_file(&format!("{IGNORE}\n#[test]\nfn t() {{}}\n"));
    assert!(
        found.iter().any(|v| v.contains("forbidden line added")),
        "{found:?}"
    );
    assert!(found.iter().any(|v| v.contains("not allowed")), "{found:?}");
}

#[test]
fn a_new_test_file_may_include_only_data_files_inside_the_repository() {
    for fine in [
        "const S: &str = include_str!(\"data/minimal.json\");",
        "const S: &str = include_str!(\"../../../scenarios/swarm-100k.json\");",
        "const B: &[u8] = include_bytes ! ( \"data/x.png\" );",
        "mod support;",
    ] {
        let found = new_file(&format!("{fine}\n#[test]\nfn t() {{}}\n"));
        assert!(found.is_empty(), "{fine}: {found:?}");
    }
    for bad in [
        "include!(\"x.rs\");",
        "const S: &str = include_str!(\"x.rs\");",
        "const S: &str = include_str!(\"/etc/x.json\");",
        "const S: &str = include_str!(\"../../../../x.json\");",
        "const S: &str = include_str!(concat!(\"x\", \".json\"));",
        "// include_str!(\"a.json\")\nconst S: &str = include_str!(concat!(\"x\", \".rs\"));",
        "const S: &str = include_str!(r\"data/minimal.json\");",
    ] {
        let found = new_file(&format!("{bad}\n#[test]\nfn t() {{}}\n"));
        assert!(
            found.iter().any(|v| v.contains("include")),
            "{bad}: {found:?}"
        );
    }
}

#[test]
fn only_data_files_may_be_added_or_changed_beside_tests() {
    for path in [
        "crates/a/tests/data/x.json",
        "crates/a/tests/x.txt",
        "xtask/tests/data/y.png",
        "crates/a/tests/shaders/s.wgsl",
        "crates/a/tests/t.csv",
    ] {
        let found = after(&[("README", "x\n")], rewrite(path, "1\n".to_string()));
        assert!(found.is_empty(), "{path}: {found:?}");
    }
    for path in [
        "crates/a/tests/data/x.toml",
        "crates/a/tests/run.sh",
        "xtask/tests/support/blob",
        "crates/a/tests/x.JSON.rs.bak",
    ] {
        let found = after(&[("README", "x\n")], rewrite(path, "1\n".to_string()));
        assert!(
            found
                .iter()
                .any(|v| v.contains(path) && v.contains("not a data file")),
            "{path}: {found:?}"
        );
        let changed = after(&[(path, "1\n")], rewrite(path, "1\n2\n".to_string()));
        assert!(
            changed.iter().any(|v| v.contains("not a data file")),
            "{path}: {changed:?}"
        );
    }
}

#[test]
fn a_renamed_or_hidden_include_builtin_is_caught() {
    for bad in [
        // The reviewer's payload: the renamed builtin pulls a data file holding an ignored test into this file.
        "use std::include as inc;\ninc!(\"x.txt\");",
        "use core::include_str as s;\nconst S: &str = s!(\"data/a.json\");",
        "use std::{fmt, include as inc};",
        "pub use std::include;",
        "const S: &str = std::include_str!(concat!(\"x\", \".rs\"));",
        // Offset tricks: a data include in a string or under stringify! must not pay for a real one.
        "const A: &str = stringify!(include_str!(\"data/a.json\"));\ninclude!(\"x.rs\");",
        "const A: &str = \"include_str!(\\\"data/a.json\\\")\";\ninclude!(\"x.rs\");",
    ] {
        let found = new_file(&format!("{bad}\n#[test]\nfn t() {{}}\n"));
        assert!(
            found.iter().any(|v| v.contains("include")),
            "{bad}: {found:?}"
        );
    }
}

#[test]
fn a_new_test_file_may_not_rename_anything_from_std_or_core() {
    for bad in [
        "use std::fmt::Display as Show;",
        "use core::{fmt, cmp::max as biggest};",
        "pub(crate) use ::std::vec::Vec as V;",
        "extern crate std as s;",
    ] {
        let found = new_file(&format!("{bad}\n#[test]\nfn t() {{}}\n"));
        assert!(
            found.iter().any(|v| v.contains("renames")),
            "{bad}: {found:?}"
        );
    }
    let fine = "use std::fmt::Write as _;\nuse crate_x::thing as other;\n#[test]\nfn t() {}\n";
    let found = new_file(fine);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_change_hidden_by_lossy_utf8_is_still_caught() {
    let repo = TempRepo::new();
    let path = "crates/a/tests/t.rs";
    std::fs::create_dir_all(repo.path.join("crates/a/tests")).unwrap();
    std::fs::write(repo.path.join(path), b"// \xff\n#[test]\nfn t() {}\n").unwrap();
    let parent = repo.commit(&[]);
    std::fs::write(repo.path.join(path), b"// \xfe\n#[test]\nfn t() {}\n").unwrap();
    let candidate = repo.commit(&[]);
    let found = protected_violations(&repo.path, &parent, &candidate).unwrap();
    assert!(found.iter().any(|v| v.contains(IMMUTABLE)), "{found:?}");
}
