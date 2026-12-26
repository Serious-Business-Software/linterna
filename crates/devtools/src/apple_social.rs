//! What a game with leaderboards and achievements needs in its Xcode project (GS-15): the `LinternaGameCenter` class in
//! the services framework, Apple's names for the game's achievements and boards, the Game Center entitlement, and the
//! text iOS shows before a game may see the player's friends. A game asks for it with `services = ["social"]` under
//! `[package.metadata.linterna]`; the rest is in the optional `game_center` table there.

use crate::apple_store::FRAMEWORK;
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

const SWIFT: &str = include_str!("LinternaGameCenter.swift");
const SOURCE: &str = "LinternaGameCenter.swift";
const IDS: &str = "LinternaGameCenterIds.swift";
/// What Apple requires of an app that uses Game Center.
pub const ENTITLEMENT: &str = "com.apple.developer.game-center";
const TABLE: &str = "package.metadata.linterna.game_center";

/// The entitlements of an iPhone game that has none of its own.
pub const IOS_ENTITLEMENTS: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">
<plist version=\"1.0\">
<dict>
</dict>
</plist>
";

/// A game's settings for Game Center.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameCenter {
    /// Why the game asks for the player's friends. Without it the friend lists are unavailable.
    pub friends: Option<String>,
    /// Apple's id for each of the game's achievements. One that is not here has the same id at both.
    pub achievements: BTreeMap<String, String>,
    /// Apple's id for each of the game's score tables, as for achievements.
    pub leaderboards: BTreeMap<String, String>,
}

impl GameCenter {
    /// Read from a game's `[package.metadata.linterna]`, whose value for a key is `setting(key)`. `None` for a game
    /// that does not list the `social` service.
    pub fn of<'a>(setting: impl Fn(&str) -> Option<&'a Value>) -> Result<Option<GameCenter>> {
        let names = setting("services").and_then(Value::as_array);
        if !names.is_some_and(|names| names.iter().any(|name| name == "social")) {
            return Ok(None);
        }
        let mut found = GameCenter::default();
        let empty = Map::new();
        let table = match setting("game_center") {
            None | Some(Value::Null) => &empty,
            Some(value) => value
                .as_object()
                .with_context(|| format!("{TABLE} must be a table"))?,
        };
        for (key, value) in table {
            match key.as_str() {
                "friends" => {
                    let text = value.as_str().filter(|text| !text.trim().is_empty());
                    let text = text.with_context(|| {
                        format!("{TABLE}.friends must be the text that tells the player why")
                    })?;
                    found.friends = Some(text.into());
                }
                "achievements" => found.achievements = ids(TABLE, key, value)?,
                "leaderboards" => found.leaderboards = ids(TABLE, key, value)?,
                _ => bail!("{TABLE} has no setting `{key}`"),
            }
        }
        Ok(Some(found))
    }

    /// The app's `Info.plist` line about friends for a `project.yml`, or nothing.
    pub fn plist_line(&self) -> String {
        // A JSON string is a YAML one too.
        self.friends.as_ref().map_or(String::new(), |text| {
            format!(
                "        NSGKFriendListUsageDescription: {}\n",
                Value::from(text.as_str())
            )
        })
    }

    fn swift_ids(&self) -> String {
        let mut text = String::from(
            "// Apple's ids for this game's achievements and score tables, from its Cargo.toml. Written by the project\n// generator.\n\n",
        );
        for (name, ids) in [
            ("linternaAchievementIds", &self.achievements),
            ("linternaBoardIds", &self.leaderboards),
        ] {
            // Writing into a String cannot fail.
            let _ = writeln!(text, "let {name}: [String: String] = [");
            for (ours, apples) in ids {
                let _ = writeln!(text, "    \"{ours}\": \"{apples}\",");
            }
            text.push_str(if ids.is_empty() { "    :\n]\n" } else { "]\n" });
        }
        text
    }
}

/// The `key` of the manifest's `table`: the game's ids and the platform's for them, which are up to 100 letters, digits,
/// `.`, `_` and `-`.
pub(crate) fn ids(table: &str, key: &str, value: &Value) -> Result<BTreeMap<String, String>> {
    let entries = value
        .as_object()
        .with_context(|| format!("{table}.{key} must be a table of ids"))?;
    let plain = |id: &str, more: &str| {
        id.chars()
            .all(|c| c.is_ascii_alphanumeric() || more.contains(c))
    };
    let mut found = BTreeMap::new();
    for (ours, theirs) in entries {
        let theirs = theirs.as_str().unwrap_or_default();
        ensure!(
            (1..=100).contains(&theirs.len()) && plain(theirs, "._-") && plain(ours, "_-"),
            "{table}.{key}.{ours} must be the platform's id: up to 100 letters, digits, `.`, `_` and `-`"
        );
        found.insert(ours.clone(), theirs.to_string());
    }
    Ok(found)
}

/// Writes the class and its ids into the framework's folder in the project folder `dir`, or removes the ones an
/// earlier run wrote when the game no longer asks for them.
pub fn write_source(dir: &Path, game_center: Option<&GameCenter>) -> Result<()> {
    let folder = dir.join(FRAMEWORK);
    let Some(game_center) = game_center else {
        for name in [SOURCE, IDS] {
            if folder.join(name).is_file() {
                fs::remove_file(folder.join(name))?;
            }
        }
        return Ok(());
    };
    fs::create_dir_all(&folder)?;
    fs::write(folder.join(SOURCE), SWIFT)?;
    fs::write(folder.join(IDS), game_center.swift_ids())?;
    Ok(())
}

/// Writes the entitlements at `path` from `basis` with `keys` added, for a game that has none yet. They are the
/// game's own once written, so afterwards this only checks that they allow Game Center.
pub fn write_entitlements(path: &Path, basis: &str, keys: &[&str]) -> Result<()> {
    if path.is_file() {
        ensure!(
            fs::read_to_string(path)?.contains(ENTITLEMENT),
            "{} does not allow Game Center, which `services = [\"social\"]` asks for: add \
             <key>{ENTITLEMENT}</key><true/> to it",
            path.display()
        );
        return Ok(());
    }
    let added: String = keys
        .iter()
        .map(|key| format!("    <key>{key}</key>\n    <true/>\n"))
        .collect();
    fs::write(path, basis.replace("</dict>", &format!("{added}</dict>")))?;
    Ok(())
}
