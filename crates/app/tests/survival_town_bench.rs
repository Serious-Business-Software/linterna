//! The survival bench also stands its horde in the generated town, and the town has a config file.

use app::cli::{Subcommands, Tool};
use app::survival_bench::{run_bench, run_bench_in};
use clap::Parser;

#[test]
fn the_town_bench_hunts_with_the_whole_horde_and_repeats() {
    let town = run_bench_in(true, 42, 2000, 20, 3).expect("town bench");
    assert!(town.town);
    assert_eq!(town.zombies, 2000);
    assert_eq!(town.hunting, 2000);
    assert_eq!(town.slowest.len(), 3);
    let again = run_bench_in(true, 42, 2000, 20, 0).expect("town bench again");
    assert_eq!(again.hash, town.hash);
    let slice = run_bench(42, 2000, 20).expect("slice bench");
    assert!(!slice.town);
    assert_ne!(slice.hash, town.hash);
}

#[test]
fn the_cli_takes_a_town_flag() {
    let tool = Tool::try_parse_from(["linterna", "survival-bench", "--town", "--ticks", "5"])
        .expect("flags parse");
    match tool.command {
        Subcommands::SurvivalBench(args) => {
            assert!(args.town);
            assert_eq!(args.ticks, 5);
        }
        _ => panic!("expected survival-bench"),
    }
}

#[test]
fn the_town_config_file_turns_the_town_on() {
    let config: survival::RunConfig =
        serde_json::from_str(include_str!("../../survival/town.json")).expect("town.json parses");
    assert!(config.town);
    assert!(config.start_zombies > 0 && config.start_zombies <= config.zombie_cap);
}
