use xtask::gate::checks::red_green::{RedResult, changed_test_files, classify_parent_run};

#[test]
fn a_panicking_test_is_an_assertion() {
    let out = "running 1 test\nthread 'x' panicked at crates/a/tests/t.rs:3:5:\nassertion failed\n";
    assert_eq!(classify_parent_run(out, false), RedResult::Assertion);
}

#[test]
fn only_missing_symbol_errors_are_missing_symbols() {
    let out = "error[E0425]: cannot find function `f`\nerror[E0433]: failed to resolve\nerror: could not compile `a`\n";
    assert_eq!(classify_parent_run(out, false), RedResult::MissingSymbols);
}

#[test]
fn other_compile_errors_are_reported_by_code() {
    let out = "error[E0308]: mismatched types\nerror[E0425]: no\nerror[E0308]: again\n";
    assert_eq!(
        classify_parent_run(out, false),
        RedResult::OtherCompileError(vec!["E0308".into()])
    );
    assert_eq!(
        classify_parent_run("error: could not compile `a`\n", false),
        RedResult::OtherCompileError(vec![])
    );
}

#[test]
fn a_green_run_is_passed() {
    assert_eq!(
        classify_parent_run("test result: ok. 1 passed", true),
        RedResult::Passed
    );
}

#[test]
fn changed_test_files_ignore_support_and_non_test_paths() {
    let status = "A\0crates/a/tests/new.rs\0M\0xtask/tests/old.rs\0M\0crates/a/tests/support/mod.rs\0\
                  A\0crates/a/src/lib.rs\0D\0crates/a/tests/gone.rs\0M\0crates/a/tests/sub/x.rs\0";
    let files = changed_test_files(status);
    let got: Vec<(&str, &str, &str)> = files
        .iter()
        .map(|f| (f.status.as_str(), f.krate.as_str(), f.stem.as_str()))
        .collect();
    assert_eq!(got, vec![("A", "a", "new"), ("M", "xtask", "old")]);
}

#[test]
fn missing_module_and_private_item_errors_count_as_missing_symbols() {
    for code in ["E0583", "E0603", "E0616"] {
        let out = format!("error[{code}]: x\nerror: could not compile `a`\n");
        assert_eq!(
            classify_parent_run(&out, false),
            RedResult::MissingSymbols,
            "{code}"
        );
    }
}
