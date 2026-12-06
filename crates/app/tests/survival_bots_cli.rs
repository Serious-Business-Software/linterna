//! Tests for careless and greedy policies and the `linterna survival-bots` CLI subcommand.

use std::process::Command;

use app::cli::{BotChoice, Subcommands, Tool};
use app::survival_bots::{BotKind, BotRunConfig, run_bot};
use clap::Parser;
use serde_json::Value;

#[test]
fn survival_bots_cli_flags_parse_and_produce_byte_identical_output() {
    let parsed = Tool::try_parse_from([
        "linterna",
        "survival-bots",
        "--bot",
        "all",
        "--seeds",
        "2",
        "--days",
        "1",
        "--set",
        "/day_ticks=600",
        "--json",
    ])
    .expect("survival-bots flags must parse");
    match parsed.command {
        Subcommands::SurvivalBots(args) => {
            assert_eq!(args.bot, BotChoice::All);
            assert_eq!(args.seeds, 2);
            assert_eq!(args.days, 1);
            assert_eq!(args.set, vec!["/day_ticks=600"]);
            assert!(args.json);
        }
        _ => panic!("expected SurvivalBots subcommand"),
    }

    let args = [
        "survival-bots",
        "--bot",
        "all",
        "--seeds",
        "2",
        "--days",
        "1",
        "--set",
        "/day_ticks=600",
    ];
    let first = Command::new(env!("CARGO_BIN_EXE_linterna"))
        .args(args)
        .output()
        .unwrap();
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let second = Command::new(env!("CARGO_BIN_EXE_linterna"))
        .args(args)
        .output()
        .unwrap();
    assert!(second.status.success());
    assert_eq!(
        first.stdout, second.stdout,
        "table output must be byte-identical"
    );
    let table = String::from_utf8(first.stdout).unwrap();
    for label in [
        "Bot: sneaky",
        "Bot: careless",
        "Bot: greedy",
        "survived_night_1:",
        "died_before_day_3:",
        "days_survived",
        "causes_of_death:",
    ] {
        assert!(table.contains(label), "missing {label:?} in:\n{table}");
    }

    let j1 = Command::new(env!("CARGO_BIN_EXE_linterna"))
        .args(args)
        .arg("--json")
        .output()
        .unwrap();
    let j2 = Command::new(env!("CARGO_BIN_EXE_linterna"))
        .args(args)
        .arg("--json")
        .output()
        .unwrap();
    assert!(j1.status.success());
    assert_eq!(j1.stdout, j2.stdout, "JSON output must be byte-identical");
    let reports: Value = serde_json::from_slice(&j1.stdout).unwrap();
    let arr = reports.as_array().expect("JSON reports array");
    assert_eq!(arr.len(), 3);
    assert_eq!(arr[0]["bot"], "sneaky");
    assert_eq!(arr[1]["bot"], "careless");
    assert_eq!(arr[2]["bot"], "greedy");
}

#[test]
fn careless_runs_and_never_barricades_while_greedy_walks_quietly() {
    let cfg = BotRunConfig {
        seeds: 1,
        days: 1,
        sets: vec!["/day_ticks=900".into(), "/zombie_cap=0".into()],
    };
    let careless = run_bot(BotKind::Careless, &cfg).expect("careless run");
    assert!(
        careless.runs[0].run_steps > 0,
        "careless must run everywhere"
    );
    assert_eq!(
        careless.runs[0].barricades, 0,
        "careless must never barricade"
    );

    let greedy = run_bot(BotKind::Greedy, &cfg).expect("greedy run");
    assert_eq!(greedy.runs[0].gunshots, 0, "greedy must never fire the gun");
    assert_eq!(greedy.runs[0].run_steps, 0, "greedy must walk quietly");
}
