use xtask::gate::checks::tests::failure_detail;

#[test]
fn a_failure_shows_the_failing_test_not_the_later_running_lines() {
    let mut out =
        String::from("running 2 tests\ntest a ... ok\ntest b ... FAILED\n\nfailures:\n\n");
    out +=
        "---- b stdout ----\nthread 'b' panicked at src/x.rs:1:1:\nassertion failed: lavapipe\n\n";
    out += "failures:\n    b\n\ntest result: FAILED. 1 passed; 1 failed\n";
    for i in 0..40 {
        out += &format!("     Running tests/t{i}.rs (target/debug/deps/t{i})\n");
    }
    let shown = failure_detail(&out);
    assert!(shown.contains("---- b stdout ----"), "{shown}");
    assert!(shown.contains("assertion failed: lavapipe"), "{shown}");
    assert!(!shown.contains("Running tests/t39.rs"), "{shown}");
}

#[test]
fn without_a_failures_section_the_tail_is_shown() {
    let out: String = (0..40).map(|i| format!("line {i}\n")).collect();
    let shown = failure_detail(&out);
    assert!(
        shown.contains("line 39") && !shown.contains("line 10\n"),
        "{shown}"
    );
}
