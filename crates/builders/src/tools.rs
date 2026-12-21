//! Finding out what a machine has, for a builder's `needs`.

use crate::Need;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The program called `name` on the `PATH`.
pub fn on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|file| file.is_file())
}

/// The need for Rust's `target`, unless the toolchain cargo runs with here has it.
pub fn rust_target(root: &Path, target: &str) -> Option<Need> {
    missing_target(Command::new("rustc").current_dir(root), target)
}

/// [`rust_target`] for a build that runs cargo in a clean environment, as an Xcode project's Run Script does: there
/// `root` alone picks the toolchain, not the one `cargo xtask` was started with.
pub fn rust_target_for_script(root: &Path, target: &str) -> Option<Need> {
    let mut rustc = Command::new("rustc");
    missing_target(
        rustc.current_dir(root).env_remove("RUSTUP_TOOLCHAIN"),
        target,
    )
}

fn missing_target(rustc: &mut Command, target: &str) -> Option<Need> {
    let output = rustc
        .args(["--print", "target-libdir", "--target", target])
        .output();
    let has = output.is_ok_and(|o| {
        o.status.success() && Path::new(String::from_utf8_lossy(&o.stdout).trim()).is_dir()
    });
    (!has).then(|| {
        let fix = format!("In the repository, run `rustup target add {target}`.");
        Need::new(format!("Rust's {target} target"), fix)
    })
}
