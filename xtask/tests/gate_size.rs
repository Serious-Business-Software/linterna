mod support;

use support::{TempRepo, lines};
use xtask::{Report, Status, Tier, changed_source_lines};

fn count_for(source_lines: usize) -> u32 {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("crates/a/src/lib.rs", "// base\n")]);
    let candidate = repo.commit(&[
        (
            "crates/a/src/lib.rs",
            &format!("// base\n{}", lines(source_lines)),
        ),
        ("crates/a/tests/t.rs", &lines(50)),
    ]);
    changed_source_lines(&repo.path, &parent, &candidate).unwrap()
}

#[test]
fn counts_only_source_lines() {
    assert_eq!(count_for(301), 301);
}

#[test]
fn counts_the_limit_exactly() {
    assert_eq!(count_for(300), 300);
}

#[test]
fn failed_report_ends_with_gate_fail() {
    let mut report = Report::default();
    report.add("size", Status::Pass, "ok");
    report.add("clean", Status::Fail, "dirty");
    assert!(report.failed());
    let path = std::env::temp_dir().join(format!("xtask-report-{}.md", std::process::id()));
    report.write(&path, Tier::Step).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    assert_eq!(text.lines().last(), Some("GATE: FAIL"));
}

#[test]
fn unresolvable_parent_still_writes_a_failing_report() {
    let repo = TempRepo::new();
    repo.commit(&[("README.md", "x\n")]);
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_xtask"))
        .current_dir(&repo.path)
        .args(["gate", "--parent", "no-such-ref"])
        .status()
        .unwrap();
    assert!(!status.success());
    let dir = repo.path.join("target/gate");
    let report = std::fs::read_dir(dir)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let text = std::fs::read_to_string(report).unwrap();
    assert_eq!(text.lines().last(), Some("GATE: FAIL"));
    assert!(text.contains("did not resolve"));
}
