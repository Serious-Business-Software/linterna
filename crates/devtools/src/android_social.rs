//! What a game with leaderboards and achievements needs in its Android project (GS-19) besides its Kotlin file: the
//! number Play Console gives the game and Google's ids for its achievements and boards. A game asks for it with
//! `services = ["social"]` and the `play_games` table under `[package.metadata.linterna]`.

use crate::apple_social::ids;
use anyhow::{Context, Result, bail};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt::Write as _;

const TABLE: &str = "package.metadata.linterna.play_games";

/// A game's settings for Google Play Games.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlayGames {
    /// The project number of the game's Play Games Services in Play Console.
    pub app_id: String,
    /// Google's id for each of the game's achievements. One that is not here is never sent.
    pub achievements: BTreeMap<String, String>,
    /// Google's id for each of the game's score tables, as for achievements.
    pub leaderboards: BTreeMap<String, String>,
}

impl PlayGames {
    /// Read from a game's `[package.metadata.linterna]`. `None` for a game that does not list the `social` service or
    /// has no `play_games` table, since there is no Play Games without a number from Play Console.
    pub fn of(settings: &Value) -> Result<Option<PlayGames>> {
        let names = settings.get("services").and_then(Value::as_array);
        let asks = names.is_some_and(|names| names.iter().any(|name| name == "social"));
        let table = settings.get("play_games").filter(|t| !t.is_null());
        let (true, Some(table)) = (asks, table) else {
            return Ok(None);
        };
        let table = table
            .as_object()
            .with_context(|| format!("{TABLE} must be a table"))?;
        let mut found = PlayGames::default();
        for (key, value) in table {
            match key.as_str() {
                "app_id" => found.app_id = value.as_str().unwrap_or_default().into(),
                "achievements" => found.achievements = ids(TABLE, key, value)?,
                "leaderboards" => found.leaderboards = ids(TABLE, key, value)?,
                _ => bail!("{TABLE} has no setting `{key}`"),
            }
        }
        let number = |id: &str| !id.is_empty() && id.chars().all(|c| c.is_ascii_digit());
        if !number(&found.app_id) {
            bail!("{TABLE}.app_id must be the project number from Play Console, in quotes");
        }
        Ok(Some(found))
    }

    /// The Kotlin file with the ids.
    pub fn ids_kt(&self) -> String {
        let mut text = String::from(
            "package {ID}\n\n// Google's ids for this game's achievements and score tables, from its Cargo.toml. Written by\n// `cargo xtask android`.\n",
        );
        for (name, ids) in [
            ("linternaAchievementIds", &self.achievements),
            ("linternaBoardIds", &self.leaderboards),
        ] {
            // Writing into a String cannot fail.
            let _ = writeln!(text, "\ninternal val {name} = mapOf<String, String>(");
            for (ours, googles) in ids {
                let _ = writeln!(text, "    \"{ours}\" to \"{googles}\",");
            }
            text.push_str(")\n");
        }
        text
    }
}
