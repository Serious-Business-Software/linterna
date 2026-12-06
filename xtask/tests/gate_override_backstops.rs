mod support;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use support::TempRepo;
use xtask::gate::checks::tests::{Exe, answer_key_with, doc_tests, run_override};

/// A fake libtest binary. Every run first prints `printed`. `--list` prints `name: test` lines (only the positional
/// filter, if any, unless `list_all`); a run with `--skip` exits 0; a run of one test with `--exact` exits with that
/// test's code in `codes` (0 with libtest's `1 passed` summary, -1 meaning exit 0 without it); any other run exits 0.
fn fake(dir: &Path, name: &str, codes: &[(&str, i32)], printed: &[&str], list_all: bool) -> Exe {
    let list: String = codes.iter().map(|(t, _)| format!("\"{t}\" ")).collect();
    let ok: String = printed.iter().map(|t| format!("echo '{t}'\n")).collect();
    let cases: String = codes
        .iter()
        .map(|(t, c)| match c {
            // 0 passes with libtest's summary line, -1 exits 0 without it.
            0 => format!("    \"{t}\") echo 'test result: ok. 1 passed; 0 failed'; exit 0;;\n"),
            -1 => format!("    \"{t}\") exit 0;;\n"),
            _ => format!("    \"{t}\") exit {c};;\n"),
        })
        .collect();
    let all = if list_all { "1" } else { "" };
    let script = format!(
        "#!/bin/sh\nprev=\"\"; filter=\"\"; list=\"\"; skip=\"\"; exact=\"\"\nfor a in \"$@\"; do\n  case \"$a\" in\n    --list) list=1;; --skip) skip=1;; --exact) exact=1;;\n    --*) ;;\n    *) if [ \"$prev\" != \"--skip\" ]; then filter=\"$a\"; fi;;\n  esac\n  prev=\"$a\"\ndone\n{ok}if [ -n \"$list\" ]; then\n  for t in {list}; do\n    if [ -n \"{all}\" ] || [ -z \"$filter\" ] || [ \"$t\" = \"$filter\" ]; then echo \"$t: test\"; fi\n  done\n  exit 0\nfi\nif [ -n \"$skip\" ]; then exit 0; fi\nif [ -n \"$exact\" ]; then\n  case \"$filter\" in\n{cases}  esac\nfi\nexit 0\n"
    );
    let path = dir.join(name);
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    Exe {
        name: name.into(),
        path,
        dir: dir.into(),
    }
}

fn allow() -> Vec<String> {
    vec!["a::beta".to_string()]
}

#[test]
fn every_other_test_of_the_named_binary_passing_alone_passes() {
    let repo = TempRepo::new();
    let exes = vec![
        fake(&repo.path, "a", &[("alpha", 0), ("beta", 101)], &[], false),
        fake(&repo.path, "b", &[("beta", 1), ("gamma", 1)], &[], false),
    ];
    let verdict = run_override(&exes, &allow()).unwrap();
    assert!(verdict.contains("a::beta"), "{verdict}");
}

#[test]
fn a_binary_that_exits_0_only_when_skipping_still_fails() {
    let repo = TempRepo::new();
    let exes = vec![fake(
        &repo.path,
        "a",
        &[("alpha", 1), ("beta", 101)],
        &[],
        false,
    )];
    let refused = run_override(&exes, &allow()).unwrap_err();
    assert!(refused.contains("alpha"), "{refused}");
}

#[test]
fn printed_ok_lines_do_not_count() {
    let repo = TempRepo::new();
    let printed = ["test alpha ... ok", "test result: ok. 1 passed"];
    let exes = vec![fake(
        &repo.path,
        "a",
        &[("alpha", 1), ("beta", 101)],
        &printed,
        false,
    )];
    assert!(run_override(&exes, &allow()).is_err());
}

#[test]
fn a_test_whose_exact_listing_is_not_one_entry_fails() {
    let repo = TempRepo::new();
    let exes = vec![fake(
        &repo.path,
        "a",
        &[("alpha", 0), ("beta", 101)],
        &[],
        true,
    )];
    assert!(run_override(&exes, &allow()).is_err());
}

const ROOT: &str = "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"3\"\n";
const MANIFEST: &str = "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";

fn workspace(repo: &TempRepo, lib: &str) -> String {
    repo.commit(&[
        (".gitignore", "target\nCargo.lock\n"),
        ("Cargo.toml", ROOT),
        ("crates/a/Cargo.toml", MANIFEST),
        ("crates/a/src/lib.rs", lib),
        (
            "crates/a/tests/t.rs",
            "#[test]\nfn old() { assert_eq!(a::f(), 1); }\n",
        ),
    ])
}

const DOCUMENTED: &str = "/// ```\n/// assert_eq!(a::f(), 1);\n/// ```\npub fn f() -> i32 { 1 }\n";

#[test]
fn doc_tests_are_counted() {
    let repo = TempRepo::new();
    workspace(&repo, "pub fn f() -> i32 { 1 }\n");
    let target = repo.path.join("target");
    assert_eq!(doc_tests(&repo.path, &target), Ok(0));
    workspace(&repo, DOCUMENTED);
    assert_eq!(doc_tests(&repo.path, &target), Ok(1));
}

#[test]
fn a_workspace_with_a_doc_test_refuses_the_override() {
    let repo = TempRepo::new();
    let parent = workspace(&repo, DOCUMENTED);
    let candidate = repo.commit(&[("crates/a/src/lib.rs", &DOCUMENTED.replace("{ 1 }", "{ 2 }"))]);
    let refused = answer_key_with(&repo.path, &parent, &candidate, &["t::old".into()])
        .unwrap()
        .unwrap_err();
    assert!(refused.contains("doc-test"), "{refused}");
}

#[test]
fn a_test_run_alone_must_also_report_one_passed() {
    let repo = TempRepo::new();
    let exes = vec![fake(
        &repo.path,
        "a",
        &[("alpha", -1), ("beta", 101)],
        &[],
        false,
    )];
    let refused = run_override(&exes, &allow()).unwrap_err();
    assert!(refused.contains("alpha"), "{refused}");
}
