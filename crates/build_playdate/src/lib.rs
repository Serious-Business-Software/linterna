//! The Playdate builder: a one-bit Linterna game that runs on `handheld`, as a `.pdx` folder for the device and its
//! simulator.
//!
//! The adapter for the device needs unsafe code and the maker's kit, so it is a project of its own, outside this
//! repository. This crate checks what is missing, writes one request as JSON and runs that project's `package_game`,
//! which builds, checks and packs the game.
#![forbid(unsafe_code)]

mod fit;
mod settings;
mod tools;

pub use settings::Settings;
pub use tools::{INTERFACE, PROJECT, Tools};

use anyhow::{Context, Result, bail, ensure};
use builders::{Artifact, Builder, GameInfo, Need, Release, Signing};
use serde_json::json;
use std::fs;
use std::path::Path;

/// Builds a one-bit game as a Playdate `.pdx` folder.
#[derive(Clone, Debug, Default)]
pub struct Playdate {
    tools: Tools,
}

impl Playdate {
    /// A builder that uses `tools` instead of what it finds on this machine, for tests.
    pub fn with_tools(tools: Tools) -> Playdate {
        Playdate { tools }
    }
}

impl Builder for Playdate {
    fn platform(&self) -> &str {
        "playdate"
    }

    fn needs(&self, game: &GameInfo, _: &Release) -> Vec<Need> {
        let mut needs = self.tools.needs();
        match Settings::of(game).and_then(|settings| fit::check(game, &settings)) {
            Ok(need) => needs.extend(need),
            Err(why) => needs.push(Need::new(why.to_string(), "Fix it in Cargo.toml.")),
        }
        needs
    }

    fn prepare(&self, game: &GameInfo, _: &Release) -> Result<()> {
        // Again: before its first release a game may have had no `Cargo.lock` to go by.
        match fit::check(game, &Settings::of(game)?)? {
            Some(need) => bail!("{}. {}", need.what, need.fix),
            None => Ok(()),
        }
    }

    fn build(&self, game: &GameInfo, release: &Release, out: &Path) -> Result<Vec<Artifact>> {
        let settings = Settings::of(game)?;
        let made = format!("{}-{}-{}.pdx", game.name(), release.version, release.build);
        let request = json!({
            "interface": INTERFACE,
            "package": game.package,
            "folder": game.dir,
            "lock": game.root.join("Cargo.lock"),
            "runner": settings.runner,
            "features": settings.features,
            "handheld": tools::handheld(game)?,
            "name": settings.name,
            "author": settings.author,
            "description": settings.description,
            "id": settings.id,
            "version": release.version,
            "build": release.build,
            "to": out.join(&made),
        });
        let file = out.join("request.json");
        let failed = || format!("writing {}", file.display());
        fs::write(&file, format!("{request:#}\n")).with_context(failed)?;
        let done = self.tools.package(&file);
        fs::remove_file(&file)?;
        done?;
        ensure!(
            out.join(&made).is_dir(),
            "the Playdate project made no {made}"
        );
        Ok(vec![Artifact::new(made, "pdx", Signing::NotNeeded)])
    }
}
