//! A Run Script starts cargo in a clean environment, so the question whether a Rust target is there must not be answered
//! by the toolchain `cargo xtask` happened to start with.

use builders::tools::{rust_target, rust_target_for_script};
use std::path::Path;
use std::process::Command;

const NAME: &str = "a_script_is_answered_by_the_folder_and_not_by_the_callers_toolchain";

#[test]
fn a_script_is_answered_by_the_folder_and_not_by_the_callers_toolchain() {
    let here = Path::new(".");
    if std::env::var_os("BUILDERS_INNER").is_some() {
        let host = std::env::var("BUILDERS_HOST").unwrap();
        assert!(rust_target(here, &host).is_some(), "no such toolchain");
        assert!(rust_target_for_script(here, &host).is_none());
        return;
    }
    let version = Command::new("rustc").arg("-vV").output().unwrap();
    let version = String::from_utf8(version.stdout).unwrap();
    let host = version.lines().find_map(|l| l.strip_prefix("host: "));
    let bogus = Command::new("rustc")
        .arg("-vV")
        .env("RUSTUP_TOOLCHAIN", "/no/such/toolchain")
        .output();
    if bogus.is_ok_and(|o| o.status.success()) {
        return; // This `rustc` is not rustup's, so no variable picks its toolchain.
    }
    let run = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", NAME])
        .env("BUILDERS_INNER", "1")
        .env("BUILDERS_HOST", host.unwrap())
        .env("RUSTUP_TOOLCHAIN", "/no/such/toolchain")
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stdout)
    );
}
