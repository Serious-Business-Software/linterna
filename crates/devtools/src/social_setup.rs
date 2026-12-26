//! `cargo xtask social <game>` (GS-21): what is left to make in App Store Connect and Play Console before a game's
//! leaderboards and achievements work, and a check of the ids in its manifest. It creates nothing in any account. The
//! lists come from the game's own binary (`linterna::SOCIAL_ENV`).

use crate::android::application_id_from_metadata;
use crate::android_social::PlayGames;
use crate::apple_social::GameCenter;
use crate::ios::{cargo_metadata, ios_bundle_identifier, package_entry};
use crate::storekit::list_of;
use anyhow::{Result, ensure};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

/// The variable `linterna::Play::run` reads (`linterna::SOCIAL_ENV`).
pub const ENV: &str = "LINTERNA_SOCIAL";
/// The most steps Google counts for one achievement.
const GOOGLE_STEPS: u32 = 10_000;

/// What a game has, as it lists it (`linterna::social::social_json`).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Has {
    /// Whether the game sets `Game::SOCIAL`.
    pub social: bool,
    pub achievements: Vec<Earned>,
    pub tables: Vec<Table>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Earned {
    pub id: String,
    pub title: String,
    pub about: String,
    pub hidden: bool,
    pub target: Option<u32>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Table {
    pub id: String,
    pub title: String,
    /// Whether the highest score is the best one.
    pub higher: bool,
}

/// An id in the manifest that the game does not have is a mistake in one of the two.
fn known(place: &str, ids: &BTreeMap<String, String>, has: &[&str]) -> Result<()> {
    for id in ids.keys() {
        ensure!(
            has.contains(&id.as_str()),
            "{place} has {id:?}, which the game does not have; it has {has:?}"
        );
    }
    Ok(())
}

impl Has {
    /// Refuses a manifest with an id the game does not have.
    pub fn check(&self, apple: &GameCenter, google: Option<&PlayGames>) -> Result<()> {
        let earned: Vec<&str> = self.achievements.iter().map(|a| a.id.as_str()).collect();
        let tables: Vec<&str> = self.tables.iter().map(|t| t.id.as_str()).collect();
        known("game_center.achievements", &apple.achievements, &earned)?;
        known("game_center.leaderboards", &apple.leaderboards, &tables)?;
        if let Some(google) = google {
            known("play_games.achievements", &google.achievements, &earned)?;
            known("play_games.leaderboards", &google.leaderboards, &tables)?;
        }
        Ok(())
    }

    /// What to make in App Store Connect for the app `bundle`.
    pub fn apple(&self, bundle: &str, ids: &GameCenter) -> String {
        let mut text = format!(
            "App Store Connect, for the app {bundle}: tick Game Center on the app's version, and under Game Center \
             make these, with the ids exactly as written:\n"
        );
        // Writing into a String cannot fail.
        for a in &self.achievements {
            let id = ids.achievements.get(&a.id).unwrap_or(&a.id);
            let hidden = if a.hidden { ", hidden" } else { "" };
            let _ = writeln!(
                text,
                "  achievement {id}{hidden}: {:?}, {:?}",
                a.title, a.about
            );
        }
        for t in &self.tables {
            let id = ids.leaderboards.get(&t.id).unwrap_or(&t.id);
            let order = if t.higher {
                "High to Low"
            } else {
                "Low to High"
            };
            let _ = writeln!(
                text,
                "  classic leaderboard {id}: {:?}, integer, submission type Best Score, sort order {order}",
                t.title
            );
        }
        text.push_str(
            "  Each achievement needs points (100 at most, 1,000 in all) and a 1024 by 1024 image.\n",
        );
        text
    }

    /// What to make in Play Console for the app `application`, and which of Google's ids the manifest lacks.
    pub fn google(&self, application: &str, ids: Option<&PlayGames>) -> String {
        let mut text = format!(
            "Play Console, for the app {application}: under Play Games Services, make these. Google makes the ids; \
             copy each into the game's manifest:\n"
        );
        if ids.is_none() {
            text.push_str(
                "  Without this table an Android app has no Play Games:\n    \
                 [package.metadata.linterna.play_games]\n    app_id = \"the project number from Play Console\"\n",
            );
        }
        let state = |id: Option<&String>, table: &str, ours: &str| match id {
            Some(id) => format!("has {id}"),
            None => format!("NOT SENT until play_games.{table} has {ours}"),
        };
        for a in &self.achievements {
            let kind = match a.target {
                Some(target) if target > GOOGLE_STEPS => {
                    format!("incremental, {GOOGLE_STEPS} steps (of {target})")
                }
                Some(target) if target > 1 => format!("incremental, {target} steps"),
                _ => "not incremental".into(),
            };
            let hidden = if a.hidden { ", hidden" } else { "" };
            let id = ids.and_then(|ids| ids.achievements.get(&a.id));
            let _ = writeln!(
                text,
                "  achievement {:?}, {:?}, {kind}{hidden}: {}",
                a.title,
                a.about,
                state(id, "achievements", &a.id)
            );
        }
        for t in &self.tables {
            let order = if t.higher { "Larger" } else { "Smaller" };
            let id = ids.and_then(|ids| ids.leaderboards.get(&t.id));
            let _ = writeln!(
                text,
                "  leaderboard {:?}, numeric with no decimal places, {order} is better: {}",
                t.title,
                state(id, "leaderboards", &t.id)
            );
        }
        text.push_str(
            "  Each achievement needs points (a multiple of 5, 2,000 in all) and a 512 by 512 icon.\n",
        );
        text
    }
}

/// The checklist for `package`, once its manifest's ids are checked.
pub fn run(root: &Path, package: &str) -> Result<String> {
    let metadata = cargo_metadata(root)?;
    let settings = &package_entry(&metadata, package)?["metadata"]["linterna"];
    let apple = GameCenter::of(|key| settings.get(key))?;
    let google = PlayGames::of(settings)?;
    let has: Has = serde_json::from_str(&list_of(root, package, ENV)?)?;
    ensure!(
        !(has.achievements.is_empty() && has.tables.is_empty()),
        "{package} has no achievements and no score tables"
    );
    let asks = apple.is_some();
    let apple = apple.unwrap_or_default();
    has.check(&apple, google.as_ref())?;
    let mut text = String::new();
    if !asks {
        let _ = writeln!(
            text,
            "Add `services = [\"social\"]` under [package.metadata.linterna] in {package}'s manifest, or its apps \
             will have no Game Center and no Play Games.\n"
        );
    }
    if !has.social {
        text.push_str(
            "Set `const SOCIAL: bool = true` on the game's `Game`, or nothing it earns is sent.\n\n",
        );
    }
    text += &has.apple(&ios_bundle_identifier(package), &apple);
    text.push('\n');
    text += &has.google(
        &application_id_from_metadata(&metadata, package)?,
        google.as_ref(),
    );
    text.push_str(
        "\nThe rest of the setup is in the guide, under Leaderboards and friends. Nothing was created in any account.\n",
    );
    Ok(text)
}
