//! `[package.metadata.linterna]` settings for Game Boy (`.gb`) cartridge builds.

use crate::header::CgbMode;
use anyhow::{Context, Result, bail, ensure};
use builders::GameInfo;
use serde_json::Value;

/// Parsed Game Boy cartridge settings for one game crate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Uppercase ASCII cartridge header title (up to 15 bytes when CGB-compatible, 16 when DMG-only).
    pub title: String,
    /// Path to the `game::Game` implementation inside the game crate (e.g. `"PocketCoin"`).
    pub game_type: String,
    /// Optional Cargo features to enable on the game crate (default features are disabled).
    pub features: Vec<String>,
    /// Game Boy Color compatibility header flag (`0x80` compatible, `0x00` DMG-only, `0xC0` CGB-only).
    pub cgb: CgbMode,
    /// Deterministic initial session seed baked into the cartridge boot sequence.
    pub seed: u32,
    /// Whether the cartridge acts on `save_to`, `load_from` and `delete_save`. The game has to implement `SaveGame`.
    pub saves: bool,
}

impl Settings {
    pub fn of(game: &GameInfo) -> Result<Settings> {
        let raw_title = opt_str(game, "gameboy_title")?.unwrap_or(&game.display_name);
        ensure!(
            !raw_title.trim().is_empty() && !raw_title.contains(['\n', '\r']),
            "gameboy_title must be a single non-empty line of text"
        );
        let cgb = match opt_str(game, "gameboy_cgb")?.unwrap_or("compatible") {
            "compatible" => CgbMode::Compatible,
            "dmg" => CgbMode::DmgOnly,
            "only" | "cgb" => CgbMode::CgbOnly,
            other => {
                bail!("gameboy_cgb must be \"compatible\", \"dmg\", or \"only\", not {other:?}")
            }
        };
        let max_len = if cgb == CgbMode::DmgOnly { 16 } else { 15 };
        let title: String = raw_title
            .chars()
            .filter(|c| c.is_ascii() && (*c as u8) >= 0x20)
            .map(|c| c.to_ascii_uppercase())
            .take(max_len)
            .collect();
        ensure!(
            !title.is_empty(),
            "gameboy_title must contain at least one printable ASCII character"
        );

        let default_type = game.name();
        let game_type = opt_rust_path(game, "gameboy_game")?
            .or_else(|| opt_rust_path(game, "web_game").ok().flatten())
            .unwrap_or(&default_type)
            .to_string();

        let features = opt_features(game, "gameboy_features")?;
        let seed = match game.setting("gameboy_seed") {
            None => 1,
            Some(v) => v
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .with_context(|| {
                    format!("gameboy_seed must be a 32-bit unsigned integer, not {v}")
                })?,
        };

        let saves = match game.setting("gameboy_saves") {
            None => false,
            Some(v) => v
                .as_bool()
                .with_context(|| format!("gameboy_saves must be true or false, not {v}"))?,
        };

        Ok(Settings {
            title,
            game_type,
            features,
            cgb,
            seed,
            saves,
        })
    }
}

fn opt_str<'a>(game: &'a GameInfo, key: &str) -> Result<Option<&'a str>> {
    let Some(val) = game.setting(key) else {
        return Ok(None);
    };
    let s = val
        .as_str()
        .with_context(|| format!("{key} must be text, not {val}"))?;
    Ok(Some(s))
}

fn opt_rust_path<'a>(game: &'a GameInfo, key: &str) -> Result<Option<&'a str>> {
    let Some(path) = opt_str(game, key)? else {
        return Ok(None);
    };
    let valid_seg = |seg: &str| {
        seg.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && seg.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    ensure!(
        !path.is_empty() && path.split("::").all(valid_seg),
        "{key} must be a valid Rust type path inside the crate, not {path:?}"
    );
    Ok(Some(path))
}

fn opt_features(game: &GameInfo, key: &str) -> Result<Vec<String>> {
    let Some(val) = game.setting(key) else {
        return Ok(Vec::new());
    };
    let arr = val
        .as_array()
        .with_context(|| format!("{key} must be a list of feature names, not {val}"))?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let s = item
            .as_str()
            .filter(|s| {
                !s.is_empty()
                    && s.chars()
                        .all(|c| c.is_ascii_alphanumeric() || "_-+.".contains(c))
            })
            .with_context(|| {
                format!("{key} entries must be valid Cargo feature names, got {item}")
            })?;
        out.push(s.to_string());
    }
    Ok(out)
}

/// Checks `Cargo.lock` metadata (when present) to ensure the game does not pull host-only native crates
/// (`winit`, `wgpu`, `cpal`, `gilrs`) when built with `--no-default-features`.
pub fn check_fit(game: &GameInfo, settings: &Settings) -> Result<Option<builders::Need>> {
    if !game.root.join("Cargo.lock").is_file() {
        return Ok(None);
    }
    let meta = cargo_metadata(game)?;
    let Some(packages) = meta["packages"].as_array() else {
        return Ok(None);
    };
    let Some(pkg) = packages
        .iter()
        .find(|p| p["name"].as_str() == Some(&game.package))
    else {
        return Ok(None);
    };
    // Verify that `winit` / `wgpu` are not unconditional (non-optional) direct dependencies.
    for dep in pkg["dependencies"].as_array().into_iter().flatten() {
        let is_normal = dep["kind"].is_null();
        let optional = dep["optional"].as_bool().unwrap_or(false);
        let name = dep["name"].as_str().unwrap_or("");
        if is_normal && !optional && ["winit", "wgpu", "cpal", "gilrs"].contains(&name) {
            return Ok(Some(builders::Need::new(
                format!(
                    "{} depends unconditionally on desktop crate `{name}`, which cannot run on Game Boy",
                    game.package
                ),
                "Put desktop window and audio dependencies behind a default Cargo feature (such as `desktop` or `window`).",
            )));
        }
        let _ = settings;
    }
    Ok(None)
}

pub(crate) fn cargo_metadata(game: &GameInfo) -> Result<Value> {
    let output =
        std::process::Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
            .current_dir(&game.root)
            .args(["metadata", "--format-version", "1", "--locked"])
            .output()
            .context("could not run `cargo metadata`")?;
    ensure!(
        output.status.success(),
        "`cargo metadata` failed: {}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(serde_json::from_slice(&output.stdout)?)
}
