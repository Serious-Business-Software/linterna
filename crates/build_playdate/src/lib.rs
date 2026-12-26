//! The Playdate builder: any Linterna game packaged as a Playdate `.pdx` bundle.
#![forbid(unsafe_code)]

pub mod tools;
pub mod wrapper;
pub use tools::Tools;

use crate::wrapper::{PlaydateConfig, PlaydateTarget, config_path, project_dir};
use anyhow::{Context, Result, ensure};
use builders::{Artifact, Builder, GameInfo, Need, Release, Signing};
use std::fs;
use std::path::Path;

/// Builds a Linterna game as a Playdate `.pdx` bundle.
#[derive(Clone, Debug, Default)]
pub struct Playdate {
    tools: Tools,
}

impl Playdate {
    /// Returns a Playdate builder configured with explicit [`Tools`].
    pub fn with_tools(tools: Tools) -> Playdate {
        Playdate { tools }
    }
}

impl Builder for Playdate {
    fn platform(&self) -> &str {
        "playdate"
    }

    fn needs(&self, game: &GameInfo, _: &Release) -> Vec<Need> {
        let cfg = match PlaydateConfig::from_game(game) {
            Ok(c) => c,
            Err(e) => {
                return vec![Need::new(
                    e.to_string(),
                    "Correct it in the game's manifest.",
                )];
            }
        };
        let mut needs = Vec::new();
        let file = config_path(game);
        if !file.is_file() {
            let what = format!("The game's config file, {}", file.display());
            let fix =
                "Write the game's default config there as JSON; Playdate embeds it at build time.";
            needs.push(Need::new(what, fix));
        }
        needs.extend(self.tools.needs(cfg.target));
        needs
    }

    fn prepare(&self, game: &GameInfo, release: &Release) -> Result<()> {
        wrapper::write(game, release, &project_dir(game))
    }

    fn build(&self, game: &GameInfo, release: &Release, out: &Path) -> Result<Vec<Artifact>> {
        let cfg = PlaydateConfig::from_game(game)?;
        let dev = "Playdate bare-metal no_std device builds require arm-none-eabi-gcc, thumbv7em-none-eabihf, and no_std core engine support; set playdate_target = \"simulator\"";
        ensure!(cfg.target != PlaydateTarget::Device, "{dev}");
        let project = project_dir(game);
        let rust = project.join("rust");
        ensure!(
            rust.join("Cargo.toml").is_file(),
            "missing wrapper at {}; run prepare first",
            rust.display()
        );
        let lib = self.tools.build_staticlib(game, &rust)?;

        let staging = out.join(format!(".playdate-staging-{}", std::process::id()));
        let _ = fs::remove_dir_all(&staging);
        let src = staging.join("source");
        let pdx_name = format!("{}-{}-{}.pdx", game.name(), release.version, release.build);
        let pdx = out.join(&pdx_name);
        let built = (|| -> Result<()> {
            copy_dir(&project.join("source"), &src)?;
            if pdx.exists() {
                fs::remove_dir_all(&pdx)?;
            }
            self.tools
                .compile_and_pack((&project.join("c/pd_shim.c"), &lib, &src, &pdx))?;
            let meta = serde_json::json!({"version": release.version, "build": release.build, "target": cfg.target.as_str()});
            Ok(fs::write(pdx.join("version.json"), format!("{meta}\n"))?)
        })();
        let _ = fs::remove_dir_all(&staging);
        built?;
        Ok(vec![Artifact::new(pdx_name, "pdx", Signing::NotNeeded)])
    }
}

fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from).with_context(|| format!("reading {}", from.display()))? {
        let entry = entry?;
        let (src, dst) = (entry.path(), to.join(entry.file_name()));
        if entry.file_type()?.is_dir() {
            copy_dir(&src, &dst)?;
        } else {
            fs::copy(&src, &dst).with_context(|| format!("copying {}", src.display()))?;
        }
    }
    Ok(())
}
