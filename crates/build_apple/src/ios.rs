//! iPhone and iPad.

use crate::xcode::{Project, STORE, Tools};
use anyhow::Result;
use builders::{Artifact, Builder, GameInfo, Need, Release};
use devtools::model_stage::ModelStage;
use devtools::models3d_pack::L3d2Profile;
use devtools::{ios::IosTarget, ios_xcode};
use std::path::Path;

/// Builds a game for the App Store on iPhone and iPad.
#[derive(Clone, Debug, Default)]
pub struct Ios {
    tools: Tools,
}

impl Ios {
    /// The same builder with other tools, such as a second copy of Xcode.
    pub fn with_tools(tools: Tools) -> Ios {
        Ios { tools }
    }
}

fn project(game: &GameInfo) -> Project {
    Project {
        name: game.name(),
        dir: game.root.join("ios").join(game.name()),
        destination: "generic/platform=iOS",
        method: STORE,
        product: "ipa",
        make: game.setup_command("ios"),
    }
}

impl Builder for Ios {
    fn platform(&self) -> &str {
        "ios"
    }

    fn needs(&self, game: &GameInfo, release: &Release) -> Vec<Need> {
        let targets = [IosTarget::Device.triple()];
        self.tools.needs(game, release, &project(game), &targets)
    }

    fn prepare(&self, game: &GameInfo, _: &Release) -> Result<()> {
        ios_xcode::write_spec(&game.root, &game.package, None)?;
        self.tools.generate(&project(game))
    }

    fn build(&self, game: &GameInfo, release: &Release, out: &Path) -> Result<Vec<Artifact>> {
        let model_stage = ModelStage {
            root: &game.root,
            package: &game.package,
            dir: &game.dir,
            profile: L3d2Profile::MobileEtc2,
            targets: &[IosTarget::Device.triple()],
            // Xcode's build script gives cargo a clean environment.
            env: &|_| None,
        }
        .write()?;
        Ok(vec![self.tools.build(
            &project(game),
            release,
            out,
            model_stage.as_deref(),
        )?])
    }
}
