mod support;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use support::TempRepo;
use xtask::gate::checks::tests::{Exe, list_count, run_override, test_executables};

/// A fake libtest binary: `--list` prints `name: test` lines (only the positional filter, if any), a run with
/// `--skip` exits `skip`, a run with a filter and `--exact` exits `exact`, any other run exits `plain`.
/// Exit codes of 200 and up kill the process with a signal instead.
fn fake(dir: &Path, name: &str, tests: &[&str], (plain, skip, exact): (i32, i32, i32)) -> Exe {
    let list: String = tests.iter().map(|t| format!("\"{t}\" ")).collect();
    let end = |code: i32| {
        if code >= 200 {
            "kill -ABRT $$".to_string()
        } else {
            format!("exit {code}")
        }
    };
    let script = format!(
        "#!/bin/sh\nprev=\"\"; filter=\"\"; list=\"\"; skip=\"\"; exact=\"\"\nfor a in \"$@\"; do\n  case \"$a\" in\n    --list) list=1;; --skip) skip=1;; --exact) exact=1;;\n    --*) ;;\n    *) if [ \"$prev\" != \"--skip\" ]; then filter=\"$a\"; fi;;\n  esac\n  prev=\"$a\"\ndone\nif [ -n \"$list\" ]; then\n  for t in {list}; do\n    if [ -z \"$filter\" ] || [ \"$t\" = \"$filter\" ]; then echo \"$t: test\"; fi\n  done\n  exit 0\nfi\nif [ -n \"$skip\" ]; then {}; fi\nif [ -n \"$exact\" ] && [ -n \"$filter\" ]; then {}; fi\n{}\n",
        end(skip),
        end(exact),
        end(plain)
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

fn allowed(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| n.to_string()).collect()
}

/// `a` holds the allowed failing test `beta` (fails alone, passes when skipped); `b` has a same-named `beta`.
fn setup(dir: &Path, a: (i32, i32, i32), b: (i32, i32, i32)) -> Vec<Exe> {
    vec![
        fake(dir, "a", &["alpha", "beta"], a),
        fake(dir, "b", &["beta", "gamma"], b),
    ]
}

#[test]
fn an_allowed_failure_is_a_recorded_override_listed_by_name() {
    let repo = TempRepo::new();
    let exes = setup(&repo.path, (1, 0, 101), (0, 0, 0));
    // F-41 rule 5: in the named binary every other test runs alone and must pass, so `a::alpha` passes alone here,
    // with libtest's summary line.
    let exact = "[ -n \"$filter\" ]; then exit 101; fi";
    let script = std::fs::read_to_string(&exes[0].path).unwrap();
    let alone = "[ -n \"$filter\" ]; then if [ \"$filter\" = beta ]; then exit 101; fi; echo 'test result: ok. 1 passed'; exit 0; fi";
    std::fs::write(&exes[0].path, script.replacen(exact, alone, 1)).unwrap();
    let verdict = run_override(&exes, &allowed(&["a::beta"])).unwrap();
    assert!(
        verdict.contains("a::beta") && verdict.contains("2 test executables"),
        "{verdict}"
    );
    // The unchanged fakes exit 0 when skipping but fail `a::alpha` alone, and are refused.
    let silent = setup(&repo.path, (1, 0, 101), (0, 0, 0));
    assert!(run_override(&silent, &allowed(&["a::beta"])).is_err());
}

#[test]
fn a_same_named_test_in_another_binary_still_runs_and_must_pass() {
    let repo = TempRepo::new();
    let broken = setup(&repo.path, (1, 0, 101), (101, 101, 101));
    assert!(run_override(&broken, &allowed(&["a::beta"])).is_err());
}

#[test]
fn a_named_test_that_passes_is_a_failure() {
    let repo = TempRepo::new();
    let exes = setup(&repo.path, (0, 0, 0), (0, 0, 0));
    let refused = run_override(&exes, &allowed(&["a::beta"])).unwrap_err();
    assert!(
        refused.contains("a::beta") && refused.contains("fail alone"),
        "{refused}"
    );
}

#[test]
fn a_named_test_or_binary_that_does_not_exist_is_a_failure() {
    let repo = TempRepo::new();
    let exes = setup(&repo.path, (1, 0, 101), (0, 0, 0));
    assert!(run_override(&exes, &allowed(&["a::nope"])).is_err());
    let missing = run_override(&exes, &allowed(&["zzz::beta"])).unwrap_err();
    assert!(missing.contains("matches 0"), "{missing}");
    assert!(run_override(&[], &allowed(&["a::beta"])).is_err());
    let twins = vec![
        fake(&repo.path, "a", &["beta"], (1, 0, 101)),
        fake(&repo.path, "a", &["beta"], (1, 0, 101)),
    ];
    assert!(
        run_override(&twins, &allowed(&["a::beta"]))
            .unwrap_err()
            .contains("matches 2")
    );
}

#[test]
fn another_failure_anywhere_is_not_hidden() {
    let repo = TempRepo::new();
    let other_binary = setup(&repo.path, (1, 0, 101), (1, 0, 0));
    assert!(run_override(&other_binary, &allowed(&["a::beta"])).is_err());
    let same_binary = setup(&repo.path, (1, 101, 101), (0, 0, 0));
    assert!(run_override(&same_binary, &allowed(&["a::beta"])).is_err());
}

#[test]
fn a_crash_is_never_success_or_proof() {
    let repo = TempRepo::new();
    let crashed_other = setup(&repo.path, (1, 0, 101), (250, 250, 250));
    assert!(run_override(&crashed_other, &allowed(&["a::beta"])).is_err());
    let crashed_proof = setup(&repo.path, (1, 0, 250), (0, 0, 0));
    assert!(run_override(&crashed_proof, &allowed(&["a::beta"])).is_err());
    let crashed_skip = setup(&repo.path, (1, 250, 101), (0, 0, 0));
    assert!(run_override(&crashed_skip, &allowed(&["a::beta"])).is_err());
}

#[test]
fn list_lines_are_counted_by_their_suffix() {
    assert_eq!(list_count("a: test\nb: test\n\n2 tests, 0 benchmarks\n"), 2);
    assert_eq!(list_count("\n0 tests, 0 benchmarks\n"), 0);
}

#[test]
fn test_executables_come_from_cargos_artifact_messages_only() {
    let json = [
        r#"{"reason":"compiler-artifact","target":{"name":"gate_protected"},"profile":{"test":true},"executable":"/t/deps/gate_protected-1","manifest_path":"/w/xtask/Cargo.toml"}"#,
        r#"{"reason":"compiler-artifact","target":{"name":"xtask"},"profile":{"test":false},"executable":"/t/xtask","manifest_path":"/w/xtask/Cargo.toml"}"#,
        r#"{"reason":"compiler-artifact","target":{"name":"fixed"},"profile":{"test":true},"executable":null,"manifest_path":"/w/crates/fixed/Cargo.toml"}"#,
        r#"{"reason":"build-finished","success":true}"#,
        "test t ... ok",
        "not json at all",
    ]
    .join("\n");
    let exes = test_executables(&json);
    assert_eq!(exes.len(), 1);
    assert_eq!(exes[0].name, "gate_protected");
    assert_eq!(exes[0].dir, Path::new("/w/xtask"));
    assert_eq!(exes[0].path, Path::new("/t/deps/gate_protected-1"));
}
