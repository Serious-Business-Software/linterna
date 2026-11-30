//! The browser build must not silently break: the web crate has to compile for `wasm32-unknown-unknown`.

use std::path::Path;
use std::process::Command;

const INSTALL: &str = "rustup target add wasm32-unknown-unknown";

fn workspace_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()
}

#[test]
fn the_wasm_target_is_installed() {
    let out = Command::new("rustup")
        .args(["target", "list", "--installed"])
        .current_dir(workspace_root())
        .output()
        .expect("could not run rustup to look for the wasm32-unknown-unknown target");
    let installed = String::from_utf8_lossy(&out.stdout);
    assert!(
        installed
            .lines()
            .any(|l| l.trim() == "wasm32-unknown-unknown"),
        "the wasm32-unknown-unknown target is not installed for the pinned toolchain; run `{INSTALL}`"
    );
}

#[test]
fn the_web_crate_compiles_for_wasm() {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let out = Command::new(cargo)
        .args(["check", "--target", "wasm32-unknown-unknown", "-p", "web"])
        .current_dir(workspace_root())
        .output()
        .expect("could not run cargo");
    assert!(
        out.status.success(),
        "`cargo check --target wasm32-unknown-unknown -p web` failed (if the target is missing, run `{INSTALL}`):\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
