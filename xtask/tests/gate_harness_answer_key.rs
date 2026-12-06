//! F-68: a failed answer key names the merged-harness module that breaks, and the answer-key override names a test
//! through its binary, module and test path.
mod support;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use support::TempRepo;
use xtask::gate::checks::tests::{Exe, answer_key_keeping, run_override, split_name};

const ROOT: &str = "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"3\"\n";
const MANIFEST: &str = "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\nautotests = false\n\n[[test]]\nname = \"a_tests\"\npath = \"tests/suite/main.rs\"\n";

fn fake(dir: &Path, name: &str, tests: &[&str]) -> Exe {
    let list: String = tests.iter().map(|t| format!("\"{t}\" ")).collect();
    let script = format!(
        "#!/bin/sh\nfilter=\"\"; list=\"\"; exact=\"\"; prev=\"\"\nfor a in \"$@\"; do\n  case \"$a\" in\n    --list) list=1;; --exact) exact=1;; --*) ;;\n    *) if [ \"$prev\" != \"--skip\" ]; then filter=\"$a\"; fi;;\n  esac\n  prev=\"$a\"\ndone\nif [ -n \"$list\" ]; then\n  for t in {list}; do\n    if [ -z \"$filter\" ] || [ \"$t\" = \"$filter\" ]; then echo \"$t: test\"; fi\n  done\n  exit 0\nfi\nif [ \"$filter\" = two::bad ]; then exit 101; fi\necho 'test result: ok. 1 passed'\nexit 0\n"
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

#[test]
fn the_failure_names_the_module_that_no_longer_compiles() {
    let repo = TempRepo::new();
    repo.commit(&[
        (".gitignore", "target\nCargo.lock\n"),
        ("Cargo.toml", ROOT),
        ("crates/a/Cargo.toml", MANIFEST),
        (
            "crates/a/src/lib.rs",
            "pub fn f() -> i32 { 1 }\npub fn g() -> i32 { 2 }\n",
        ),
        (
            "crates/a/tests/one.rs",
            "#[test]\nfn one() { assert_eq!(a::f(), 1); }\n",
        ),
        (
            "crates/a/tests/two.rs",
            "#[test]\nfn two() { assert_eq!(a::g(), 2); }\n",
        ),
        (
            "crates/a/tests/suite/main.rs",
            "#[path = \"../one.rs\"]\nmod one;\n#[path = \"../two.rs\"]\nmod two;\n",
        ),
    ]);
    let parent = repo.git(&["rev-parse", "HEAD"]);
    let candidate = repo.commit(&[("crates/a/src/lib.rs", "pub fn f() -> i32 { 1 }\n")]);
    let failed = answer_key_keeping(&repo.path, &parent, &candidate, &[], &[])
        .unwrap()
        .unwrap_err();
    assert!(failed.contains("a_tests::two"), "{failed}");
    assert!(failed.contains("does not compile"), "{failed}");
    assert!(!failed.contains("a_tests::one"), "{failed}");
}

#[test]
fn split_name_keeps_the_module_in_the_test_name() {
    assert_eq!(split_name("a_tests::two::works"), ("a_tests", "two::works"));
    assert_eq!(split_name("a_tests"), ("", "a_tests"));
}

#[test]
fn an_override_names_a_test_inside_a_harness_module() {
    let repo = TempRepo::new();
    let exes = vec![fake(&repo.path, "a_tests", &["one::ok", "two::bad"])];
    let allowed = ["a_tests::two::bad".to_string()];
    let verdict = run_override(&exes, &allowed).unwrap();
    assert!(verdict.contains("a_tests::two::bad"), "{verdict}");
}
