//! What a game says about its Playdate release, under `[package.metadata.linterna]`.

use anyhow::{Context, Result, ensure};
use builders::GameInfo;

/// The settings of one game, checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// The path of the game's function from a seed to a `handheld::Runner`.
    pub runner: String,
    pub features: Vec<String>,
    pub name: String,
    pub author: String,
    pub description: String,
    pub id: String,
}

impl Settings {
    pub fn of(game: &GameInfo) -> Result<Settings> {
        let package = &game.package;
        let line = |key: &str, unset: String| line(game, key).map(|set| set.unwrap_or(unset));
        let runner = line(
            "playdate_runner",
            format!("{}::runner", package.replace('-', "_")),
        )?;
        ensure!(
            runner.split("::").all(|w| word(w, "_")),
            "playdate_runner must be the path of a function, such as {package}::runner, not {runner:?}"
        );
        let name = line("playdate_name", game.display_name.clone())?;
        let lower = name.to_lowercase();
        ensure!(
            !["playdate", "panic"].iter().any(|w| lower.contains(w)),
            "the name {name:?} holds the handheld's name or its maker's, which the kit's licence does not allow; set \
             playdate_name"
        );
        let id = line(
            "playdate_bundle_id",
            format!("dev.seriousbusiness.{package}"),
        )?;
        ensure!(
            id.contains('.') && id.split('.').all(|w| word(w, "_-")),
            "playdate_bundle_id must be like com.example.game, not {id:?}"
        );
        Ok(Settings {
            runner,
            features: features(game)?,
            author: line("playdate_author", "Linterna".into())?,
            description: line("playdate_description", name.clone())?,
            name,
            id,
        })
    }
}

/// A letter, then letters, digits and any of `more`.
fn word(text: &str, more: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_alphabetic())
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || more.contains(c))
}

/// One line of text, or `None` where the key is not set.
fn line(game: &GameInfo, key: &str) -> Result<Option<String>> {
    let Some(value) = game.setting(key) else {
        return Ok(None);
    };
    let text = value.as_str().map(str::trim);
    let text = text.filter(|text| !text.is_empty() && !text.contains(['\n', '\r']));
    let text = text.with_context(|| format!("{key} must be one line of text, not {value}"))?;
    Ok(Some(text.to_string()))
}

fn features(game: &GameInfo) -> Result<Vec<String>> {
    let Some(value) = game.setting("playdate_features") else {
        return Ok(Vec::new());
    };
    let odd = |c: char| !(c.is_ascii_alphanumeric() || "_-+.".contains(c));
    let all = value.as_array().and_then(|all| {
        let name = |name: &serde_json::Value| {
            let name = name
                .as_str()
                .filter(|n| !n.is_empty() && !n.contains(odd))?;
            Some(name.to_string())
        };
        all.iter().map(name).collect()
    });
    all.with_context(|| format!("playdate_features must be a list of feature names, not {value}"))
}
