use app::cli::{CameraMode, Cli, Command, ThreadMode};
use clap::Parser;

fn run_args(extra: &[&str]) -> app::cli::RunArgs {
    let mut argv = vec!["app", "run", "--scenario", "s.json"];
    argv.extend_from_slice(extra);
    match Cli::try_parse_from(argv).expect("parses").command {
        Command::Run(a) => a,
    }
}

#[test]
fn defaults_are_multi_threaded_arena_capped_and_interactive() {
    let a = run_args(&[]);
    assert_eq!(a.scenario.to_str(), Some("s.json"));
    assert_eq!(a.threads, ThreadMode::Multi);
    assert_eq!(a.camera, CameraMode::Arena);
    assert!(!a.uncapped && !a.scripted);
    assert_eq!(a.exit_after_frames, None);
}

#[test]
fn every_flag_is_accepted() {
    let a = run_args(&[
        "--threads",
        "single",
        "--camera",
        "follow",
        "--uncapped",
        "--scripted",
        "--exit-after-frames",
        "5",
    ]);
    assert_eq!(a.threads, ThreadMode::Single);
    assert_eq!(a.camera, CameraMode::Follow);
    assert!(a.uncapped && a.scripted);
    assert_eq!(a.exit_after_frames, Some(5));
}

#[test]
fn the_scenario_is_required_and_unknown_modes_are_rejected() {
    assert!(Cli::try_parse_from(["app", "run"]).is_err());
    assert!(Cli::try_parse_from(["app", "run", "--scenario", "s", "--camera", "top"]).is_err());
}
