use clap::{Args, FromArgMatches};
use xtask::gate::GateArgs;
use xtask::gate::remote::{emit, forwarded, parse_result};
use xtask::{Report, Status};

fn parse(argv: &[&str]) -> GateArgs {
    let matches = GateArgs::augment_args(clap::Command::new("gate")).get_matches_from(argv);
    GateArgs::from_arg_matches(&matches).unwrap()
}

#[test]
fn every_verdict_flag_is_forwarded_and_nothing_else() {
    let args = parse(&[
        "gate",
        "--remote",
        "--candidate",
        "abc",
        "--parent",
        "def",
        "--full",
        "--no-test-reason",
        "docs only",
        "--allow-protected-edits",
        "xtask/gate.toml",
        "--allow-protected-edits",
        "b.rs",
        "--allow-new-member",
        "crates/n/Cargo.toml",
        "--allow-answer-key-failure",
        "t::x",
        "--allow-foreign-parent",
        "--rebaseline",
        "--keep-worktrees",
    ]);
    let want = [
        "--full",
        "--no-test-reason",
        "docs only",
        "--allow-protected-edits",
        "xtask/gate.toml",
        "--allow-protected-edits",
        "b.rs",
        "--allow-new-member",
        "crates/n/Cargo.toml",
        "--allow-answer-key-failure",
        "t::x",
        "--allow-foreign-parent",
        "--rebaseline",
    ];
    assert_eq!(forwarded(&args), want);
    let args = parse(&["gate", "--coverage-only", "adds tests", "--local"]);
    assert_eq!(forwarded(&args), ["--coverage-only", "adds tests"]);
    assert!(args.local && !args.remote);
}

#[test]
fn an_emitted_report_round_trips_through_the_remote_result() {
    let mut report = Report::default();
    report.start_clock();
    report.add("size", Status::Pass, "a | b\nc");
    report.add("twins", Status::Skip, "SKIP (inactive)");
    report.add("tests", Status::Fail, "1 failed");
    let mut v = emit(&report);
    v["xp"] = serde_json::json!({"hashes": ["00000000000000a1"]});
    v["info"] = "container".into();
    let run = parse_result(&v.to_string()).unwrap();
    assert_eq!(run.rows, report.rows);
    let names: Vec<&str> = run.timings.iter().map(|t| t.0.as_str()).collect();
    assert_eq!(names, ["size", "twins", "tests"]);
}
