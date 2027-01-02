//! `[package.metadata.linterna]` settings for Sega Master System releases.

use crate::rom::SmsRegion;
use anyhow::{Context, Result, ensure};
use builders::GameInfo;

/// Validated Master System cartridge settings for one game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub title: String,
    pub region: SmsRegion,
    pub game_type: String,
    pub features: Vec<String>,
}

impl Settings {
    pub fn of(game: &GameInfo) -> Result<Settings> {
        let title = line(game, "sms_title")?.unwrap_or_else(|| game.display_name.clone());
        let region = match line(game, "sms_region")? {
            Some(text) => SmsRegion::parse(&text)?,
            None => SmsRegion::Export,
        };
        let game_type = line(game, "sms_game")?.unwrap_or_else(|| game.name());
        ensure!(
            game_type.split("::").all(valid_ident),
            "sms_game must be a Rust type path inside {}, such as {}, not {game_type:?}",
            game.package,
            game.name()
        );
        Ok(Settings {
            title,
            region,
            game_type,
            features: features(game)?,
        })
    }
}

fn valid_ident(seg: &str) -> bool {
    seg.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && seg
            .chars()
            .all(|c: char| c.is_ascii_alphanumeric() || c == '_')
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
    let Some(value) = game.setting("sms_features") else {
        return Ok(Vec::new());
    };
    let odd = |c: char| !(c.is_ascii_alphanumeric() || "_-+.".contains(c));
    let parsed = value.as_array().and_then(|arr| {
        arr.iter()
            .map(|v| {
                let s = v.as_str().filter(|n| !n.is_empty() && !n.contains(odd))?;
                Some(s.to_string())
            })
            .collect::<Option<Vec<String>>>()
    });
    parsed.with_context(|| format!("sms_features must be a list of feature names, not {value}"))
}
