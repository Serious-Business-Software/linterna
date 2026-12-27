//! The Mac.

use crate::mac_xcode;
use crate::xcode::{Project, STORE, Tools};
use anyhow::{Result, bail};
use builders::{Artifact, Builder, GameInfo, Need, Release};
use devtools::apple_social::GameCenter;
use devtools::apple_store;
use devtools::model_stage::ModelStage;
use devtools::models3d_pack::L3d2Profile;
use std::path::Path;

/// Builds a game for the Mac App Store, or for a direct download.
#[derive(Clone, Debug, Default)]
pub struct Mac {
    tools: Tools,
}

impl Mac {
    /// The same builder with other tools, such as a second copy of Xcode.
    pub fn with_tools(tools: Tools) -> Mac {
        Mac { tools }
    }
}

fn project(game: &GameInfo) -> Result<Project> {
    let distribution = game.setting("mac_distribution");
    let (method, product) = match distribution.map(|v| v.as_str().unwrap_or_default()) {
        None | Some("app-store") => (STORE, "pkg"),
        Some("direct") => ("developer-id", "app"),
        Some(_) => bail!("mac_distribution must be \"app-store\" or \"direct\""),
    };
    Ok(Project {
        name: game.name(),
        dir: game.root.join("mac").join(game.name()),
        destination: "generic/platform=macOS",
        method,
        product,
        make: game.setup_command("mac"),
    })
}

impl Builder for Mac {
    fn platform(&self) -> &str {
        "mac"
    }

    fn needs(&self, game: &GameInfo, release: &Release) -> Vec<Need> {
        match project(game) {
            Ok(project) => self
                .tools
                .needs(game, release, &project, &mac_xcode::TARGETS),
            Err(e) => vec![Need::new(
                e.to_string(),
                "Correct it in the game's manifest.",
            )],
        }
    }

    fn prepare(&self, game: &GameInfo, release: &Release) -> Result<()> {
        let project = project(game)?;
        // StoreKit and Game Center serve only the Mac App Store's copy.
        let listed = project.method == STORE;
        let sells = listed && apple_store::sells(game.setting("services"));
        let game_center = GameCenter::of(|key| game.setting(key).filter(|_| listed))?;
        mac_xcode::write(game, release, &project.dir, sells, game_center.as_ref())?;
        self.tools.generate(&project)
    }

    fn build(&self, game: &GameInfo, release: &Release, out: &Path) -> Result<Vec<Artifact>> {
        let project = project(game)?;
        let model_stage = ModelStage {
            root: &game.root,
            package: &game.package,
            dir: &game.dir,
            profile: L3d2Profile::DesktopBc,
            targets: &mac_xcode::TARGETS,
            // Xcode's build script gives cargo a clean environment.
            env: &|_| None,
        }
        .write()?;
        let made = self
            .tools
            .build(&project, release, out, model_stage.as_deref())?;
        if release.signed && project.method != STORE {
            println!("{} is signed but not notarized", made.path.display());
        }
        Ok(vec![made])
    }
}
