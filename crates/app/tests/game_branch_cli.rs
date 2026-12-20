//! RB contract test 11 (command line): `linterna game-branch` prints the library's answer as one JSON line and exits
//! 0, and exits 1 with the error on stderr when the command is refused.

use agent::{Engine, NoProgress, parse_command};
use serde_json::Value;
use std::path::PathBuf;
use std::process::{Command, Output};

/// A scratch directory that is removed with everything in it when dropped, even if the test panics.
struct ScratchDir(PathBuf);

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(name: &str) -> ScratchDir {
    let dir = std::env::temp_dir().join(format!(
        "linterna-game-branch-{}-{name}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    ScratchDir(dir.canonicalize().unwrap())
}

/// An engine in `root` that has saved Pong, the left paddle held up for 600 ticks, as `up.json`, with
/// `release.json` holding idle inputs.
fn engine(root: &ScratchDir) -> Engine {
    let mut e = Engine::with_root(app::registry::agent_registry(), &root.0).unwrap();
    for line in [
        r#"{"command": "open", "game": "pong", "seed": 1}"#,
        r#"{"command": "step", "session": "s1", "ticks": 600, "inputs": {"players": [{"axis": [0, 1]}]}}"#,
        r#"{"command": "save", "session": "s1", "path": "up.json"}"#,
    ] {
        e.execute(parse_command(line).unwrap(), &NoProgress)
            .unwrap();
    }
    std::fs::write(root.0.join("release.json"), r#"{"players": [{}]}"#).unwrap();
    e
}

fn linterna(root: &ScratchDir, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_linterna"))
        .current_dir(&root.0)
        .arg("game-branch")
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn the_command_line_prints_the_library_answer() {
    let root = scratch("same");
    let mut e = engine(&root);
    let line = r#"{"command": "branch", "path": "up.json", "at": 300, "inputs": {"players": [{}]}, "ticks": 60, "sets": ["/ball_speed=\"14\""], "ignore_initial": true, "diff_at": [450]}"#;
    let library = serde_json::to_value(
        e.execute(parse_command(line).unwrap(), &NoProgress)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(library["response"], "branched", "{library}");
    let out = linterna(
        &root,
        &[
            "up.json",
            "--at",
            "300",
            "--inputs",
            "release.json",
            "--ticks",
            "60",
            "--set",
            "/ball_speed=\"14\"",
            "--ignore-initial",
            "--diff-at",
            "450",
        ],
    );
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{stdout} {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(stdout.lines().count(), 1, "one JSON line: {stdout}");
    let printed: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(printed, library);
}

#[test]
fn a_refused_command_exits_one_with_the_error_on_stderr() {
    let root = scratch("refused");
    let _e = engine(&root);
    for (args, needle) in [
        (&["up.json", "--set", "/nope=1"][..], "nope"),
        (&["up.json", "--inputs", "../release.json"][..], "outside"),
        (&["missing.json"][..], "missing.json"),
    ] {
        let out = linterna(&root, args);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {stderr}");
        assert!(
            out.stdout.is_empty(),
            "{args:?} printed {:?}",
            String::from_utf8_lossy(&out.stdout)
        );
        assert!(stderr.contains(needle), "{args:?}: {stderr}");
    }
}
