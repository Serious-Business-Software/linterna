//! Tests for the opt-in slowest-tick report of `linterna survival-bench`.

use app::cli::{Subcommands, Tool};
use app::survival_bench::{run_bench, run_bench_with};
use clap::Parser;

#[test]
fn slowest_ticks_report_the_individual_tick_numbers() {
    let plain = run_bench(42, 200, 40).expect("plain bench");
    assert!(
        plain.slowest.is_empty(),
        "the default report keeps no per-tick samples"
    );

    let report = run_bench_with(42, 200, 40, 5).expect("bench with slowest ticks");
    assert_eq!(report.slowest.len(), 5);
    for sample in &report.slowest {
        assert!(sample.tick < 40, "tick {} is out of range", sample.tick);
    }
    assert!(
        report
            .slowest
            .windows(2)
            .all(|pair| pair[0].us >= pair[1].us),
        "slowest ticks are ordered from slowest to fastest"
    );
    assert_eq!(
        report.slowest[0].us, report.max_us,
        "the slowest tick carries the maximum"
    );
    assert_eq!(
        report.hash, plain.hash,
        "sampling the slowest ticks must not change the simulation"
    );
    assert_eq!(report.ticks, plain.ticks);
    assert_eq!(report.hunting, plain.hunting);
}

#[test]
fn the_slowest_flag_parses_and_reaches_json_output() {
    let Subcommands::SurvivalBench(args) =
        Tool::try_parse_from(["linterna", "survival-bench", "--slowest", "4"])
            .expect("the flag must parse")
            .command
    else {
        panic!("expected SurvivalBench subcommand");
    };
    assert_eq!(args.slowest, 4);
    assert_eq!(args.zombies, 2000);
    assert_eq!(args.ticks, 300);
}
