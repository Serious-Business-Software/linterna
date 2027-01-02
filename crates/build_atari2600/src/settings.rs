//! `[package.metadata.linterna]` settings for an Atari 2600 cartridge release.

use anyhow::{Context, Result, bail, ensure};
use builders::GameInfo;

/// Validated Atari 2600 release metadata for one game crate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Rust path to the `Game` type relative to the game crate root (e.g. `StarVault`).
    pub game_type: String,
    /// Features enabled alongside `--no-default-features` when compiling the cartridge.
    pub features: Vec<String>,
    /// Television standard (`"ntsc"`).
    pub tv: String,
}

impl Settings {
    pub fn of(game: &GameInfo) -> Result<Settings> {
        let game_type = line(game, "atari2600_game")?.unwrap_or_else(|| game.name());
        ensure!(
            game_type.split("::").all(ident),
            "atari2600_game must be a Rust type path in {}, such as {}, not {game_type:?}",
            game.package,
            game.name()
        );
        let tv = line(game, "atari2600_tv")?.unwrap_or_else(|| "ntsc".into());
        if tv != "ntsc" {
            bail!("atari2600_tv must be \"ntsc\", not {tv:?}");
        }
        Ok(Settings {
            game_type,
            features: features(game)?,
            tv,
        })
    }
}

fn ident(word: &str) -> bool {
    word.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && word.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn line(game: &GameInfo, key: &str) -> Result<Option<String>> {
    let Some(value) = game.setting(key) else {
        return Ok(None);
    };
    let text = value.as_str().map(str::trim);
    let text = text.filter(|t| !t.is_empty() && !t.contains(['\n', '\r']));
    let text = text.with_context(|| format!("{key} must be one line of text, not {value}"))?;
    Ok(Some(text.to_string()))
}

fn features(game: &GameInfo) -> Result<Vec<String>> {
    let Some(value) = game.setting("atari2600_features") else {
        return Ok(Vec::new());
    };
    let odd = |c: char| !(c.is_ascii_alphanumeric() || "_-+.".contains(c));
    let all = value.as_array().and_then(|arr| {
        arr.iter()
            .map(|item| {
                let s = item
                    .as_str()
                    .filter(|n| !n.is_empty() && !n.contains(odd))?;
                Some(s.to_string())
            })
            .collect::<Option<Vec<_>>>()
    });
    all.with_context(|| format!("atari2600_features must be a list of feature names, not {value}"))
}
