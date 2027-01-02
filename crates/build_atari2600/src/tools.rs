//! Toolchain checks for Atari 2600 `.a26` builds.

use anyhow::{Context, Result, ensure};
use builders::{GameInfo, Need, tools};
use serde_json::Value;
use std::path::Path;
use std::process::{Command, Stdio};

/// Rust target used to lower `#![no_std]` game logic to integer WebAssembly before 6507 AOT compilation.
pub const TARGET: &str = "wasm32-unknown-unknown";

/// Host toolchain probes used by [`Atari2600`](crate::Atari2600).
#[derive(Clone, Debug)]
pub struct Tools {
    pub toolchain: fn(&Path) -> Vec<Need>,
}

impl Default for Tools {
    fn default() -> Tools {
        Tools {
            toolchain: default_toolchain,
        }
    }
}

fn default_toolchain(root: &Path) -> Vec<Need> {
    tools::rust_target(root, TARGET).into_iter().collect()
}

impl Tools {
    pub(crate) fn needs(&self, root: &Path) -> Vec<Need> {
        (self.toolchain)(root)
    }
}

/// Runs `cargo metadata --locked` in `game.root`.
pub(crate) fn metadata(game: &GameInfo) -> Result<Value> {
    let output = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .current_dir(&game.root)
        .args(["metadata", "--locked", "--format-version", "1"])
        .stderr(Stdio::inherit())
        .output()
        .context("could not start cargo")?;
    ensure!(
        output.status.success(),
        "cargo metadata failed ({})",
        output.status
    );
    Ok(serde_json::from_slice(&output.stdout)?)
}
