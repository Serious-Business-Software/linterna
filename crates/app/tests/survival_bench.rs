//! Tests for the headless `linterna survival-bench` performance command and deterministic horde setup.

use std::process::Command;

use app::cli::{Subcommands, Tool};
use app::survival_bench::run_bench;
use clap::Parser;
use serde_json::Value;

#[test]
fn survival_bench_cli_parses_and_runs_deterministically() {
    let parsed = Tool::try_parse_from([
        "linterna",
        "survival-bench",
        "--zombies",
        "200",
        "--ticks",
        "10",
        "--json",
    ])
    .expect("survival-bench flags must parse");
    match parsed.command {
        Subcommands::SurvivalBench(args) => {
            assert_eq!(args.zombies, 200);
            assert_eq!(args.ticks, 10);
            assert!(args.json);
        }
        _ => panic!("expected SurvivalBench subcommand"),
    }

    let first = run_bench(42, 200, 15).expect("first bench");
    let second = run_bench(42, 200, 15).expect("second bench");
    assert_eq!(first.zombies, 200);
    assert_eq!(
        first.hunting, 200,
        "all spawned bench zombies must be hunting"
    );
    assert_eq!(first.ticks, 15);
    assert_eq!(
        first.hash, second.hash,
        "bench simulation must be deterministic"
    );
    assert!(first.p99_us >= first.median_us);

    let out = Command::new(env!("CARGO_BIN_EXE_linterna"))
        .args([
            "survival-bench",
            "--zombies",
            "100",
            "--ticks",
            "10",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["zombies"], 100);
    assert_eq!(json["hunting"], 100);
    assert_eq!(json["ticks"], 10);
    assert!(json["median_us"].is_u64());
    assert!(json["p99_us"].is_u64());
}
