//! Platform lanes for the fixture game: a native headless run of every scene with frozen hashes, and
//! a wasm compile check for the crate that carries the fixture.

use physics::fixture::*;
use std::path::Path;
use std::process::Command;

const INSTALL: &str = "rustup target add wasm32-unknown-unknown";

fn workspace_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("crates/<name> sits under the workspace root")
}

#[test]
fn the_native_headless_fixture_runs_every_scene() {
    let report = headless_hashes().unwrap();
    let lines: Vec<(SceneName, u64, String)> = report
        .into_iter()
        .map(|(scene, tick, hash)| (scene, tick, hash.to_hex()))
        .collect();
    assert_eq!(
        lines,
        [
            (SceneName::Stack, 180, "ab3dac4bff46dbf8".to_string()),
            (SceneName::Joints, 120, "216bc7511f882d4c".to_string()),
            (SceneName::Bullets, 60, "c907cd52d680be1e".to_string()),
            (SceneName::Character, 90, "55633b2aee0033bd".to_string()),
        ]
    );
}

#[test]
fn the_fixture_game_compiles_for_wasm() {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let out = Command::new(cargo)
        .args([
            "check",
            "--target",
            "wasm32-unknown-unknown",
            "-p",
            "physics",
        ])
        .current_dir(workspace_root())
        .output()
        .expect("could not run cargo");
    assert!(
        out.status.success(),
        "`cargo check --target wasm32-unknown-unknown -p physics` failed (if the target is missing, run `{INSTALL}`):\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
