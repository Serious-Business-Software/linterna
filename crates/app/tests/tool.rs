use app::cli::{CameraMode, Subcommands, ThreadMode, Tool};
use clap::Parser;

fn capture(argv: &[&str]) -> app::cli::CaptureArgs {
    let Subcommands::Capture(a) = Tool::try_parse_from(argv).unwrap().command else {
        panic!("not a capture command");
    };
    a
}

#[test]
fn run_still_parses_through_the_full_command_line() {
    let t = Tool::try_parse_from(["app", "run", "--scenario", "s.json"]).unwrap();
    assert!(matches!(t.command, Subcommands::Run(_)));
}

#[test]
fn capture_takes_a_scenario_tick_out_and_optional_size_camera_and_threads() {
    let a = capture(&[
        "app",
        "capture",
        "--scenario",
        "s.json",
        "--tick",
        "600",
        "--out",
        "o.png",
    ]);
    assert_eq!(
        (a.tick, a.size, a.camera, a.threads),
        (600, [1920, 1080], CameraMode::Arena, ThreadMode::Multi)
    );
    let argv = [
        "app",
        "capture",
        "--scenario",
        "s",
        "--tick",
        "1",
        "--out",
        "o",
        "--size",
        "640x360",
        "--camera",
        "follow",
        "--threads",
        "single",
    ];
    let b = capture(&argv);
    assert_eq!(
        (b.size, b.camera, b.threads),
        ([640, 360], CameraMode::Follow, ThreadMode::Single)
    );
}

#[test]
fn a_malformed_size_is_rejected() {
    for bad in ["640", "0x360", "axb", "640x"] {
        let argv = [
            "app",
            "capture",
            "--scenario",
            "s",
            "--tick",
            "1",
            "--out",
            "o",
            "--size",
            bad,
        ];
        assert!(Tool::try_parse_from(argv).is_err(), "{bad}");
    }
}

#[test]
fn capture_prints_exactly_one_json_line_on_stdout() {
    let dir = std::env::temp_dir().join(format!("app-capture-{}", std::process::id()));
    let out = dir.join("x.png");
    let scenario = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/minimal.json");
    let run = std::process::Command::new(env!("CARGO_BIN_EXE_app"))
        .args([
            "capture",
            "--scenario",
            scenario,
            "--tick",
            "2",
            "--size",
            "64x64",
            "--out",
        ])
        .arg(&out)
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let stdout = String::from_utf8(run.stdout).unwrap();
    assert_eq!(stdout.lines().count(), 1, "{stdout:?}");
    let v: serde_json::Value = serde_json::from_str(stdout.trim()).unwrap();
    assert_eq!(v["tick"], 2);
    assert!(out.exists());
    let _ = std::fs::remove_dir_all(dir);
}
