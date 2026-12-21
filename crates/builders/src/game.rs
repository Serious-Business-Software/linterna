//! The game being released, read from its manifest with `cargo metadata`.

use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The game being released, as its manifest describes it.
#[derive(Clone, Debug)]
pub struct GameInfo {
    /// The cargo package, such as `coin_rush`.
    pub package: String,
    /// The name players see, such as `Coin Rush`.
    pub display_name: String,
    /// The repository (cargo workspace) root.
    pub root: PathBuf,
    /// The package's own folder.
    pub dir: PathBuf,
    /// The package's version as cargo reports it, its workspace's when it shares that one.
    pub(crate) version: String,
    /// `[package.metadata.linterna]`, or null.
    settings: Value,
}

impl GameInfo {
    /// Reads `package` in the workspace at `root`.
    pub fn load(root: &Path, package: &str) -> Result<GameInfo> {
        let output = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
            .current_dir(root)
            .args(["metadata", "--no-deps", "--format-version", "1"])
            .stderr(Stdio::inherit())
            .output()
            .context("could not start cargo")?;
        ensure!(
            output.status.success(),
            "cargo metadata failed ({})",
            output.status
        );
        let metadata: Value = serde_json::from_slice(&output.stdout)?;
        let entry = metadata["packages"]
            .as_array()
            .and_then(|all| all.iter().find(|p| p["name"] == package))
            .with_context(|| format!("no package {package} in {}", root.display()))?;
        let manifest = entry["manifest_path"].as_str().map(Path::new);
        Ok(GameInfo {
            package: package.to_string(),
            display_name: display_name(package),
            root: root.to_path_buf(),
            dir: manifest
                .and_then(Path::parent)
                .with_context(|| format!("cargo did not say where {package} is"))?
                .to_path_buf(),
            version: entry["version"].as_str().unwrap_or_default().to_string(),
            settings: entry["metadata"]["linterna"].clone(),
        })
    }

    /// The name used for folders and files: `coin_rush` is `CoinRush`.
    pub fn name(&self) -> String {
        let keep = |c: &char| c.is_ascii_alphanumeric();
        self.display_name.chars().filter(keep).collect()
    }

    /// The command that writes the game's project for `platform` without needing its signing: from the game's repository
    /// where that has an `xtask` of its own, else from the engine's.
    pub fn setup_command(&self, platform: &str) -> String {
        let path = if self.root.join("xtask").is_dir() {
            String::new()
        } else {
            format!(" --path {:?}", self.root.display().to_string())
        };
        let game = &self.package;
        format!("cargo xtask release {game}{path} --platform {platform} --unsigned")
    }

    /// The value of `key` under `[package.metadata.linterna]`. A builder may read any key it documents.
    pub fn setting(&self, key: &str) -> Option<&Value> {
        self.settings.get(key).filter(|v| !v.is_null())
    }
}

/// `coin_rush` becomes `Coin Rush`.
fn display_name(package: &str) -> String {
    let words = package.split(['_', '-']).filter(|w| !w.is_empty());
    let capital = |word: &str| {
        let mut chars = word.chars();
        let first = chars.next().map(|c| c.to_uppercase().to_string());
        first.unwrap_or_default() + chars.as_str()
    };
    words.map(capital).collect::<Vec<_>>().join(" ")
}
