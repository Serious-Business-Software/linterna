//! Build engines for Linterna games, kept apart from the game engine: one [`Builder`] per platform, each in a crate of
//! its own, and one release that runs them all at one version.
//!
//! A builder for another system implements [`Builder`] in its own crate, which needs nothing but this one, and a
//! game's `xtask` registers it beside the engine's: `Builders::new().with(build_web::Web).with(my_system::Builder)`.
//! The contract is `docs/superpowers/specs/2026-12-21-platform-builders-contract.md`.
#![forbid(unsafe_code)]

mod registry;

pub use registry::Builders;

use anyhow::Result;
use std::path::{Path, PathBuf};

/// The game being released, as its manifest describes it.
#[derive(Clone, Debug)]
pub struct GameInfo {
    /// The cargo package, such as `coin_rush`.
    pub package: String,
    /// The name players see, such as `Coin Rush`.
    pub display_name: String,
    /// The repository (cargo workspace) root.
    pub root: PathBuf,
    /// The package's own folder.
    pub dir: PathBuf,
}

/// What every platform builds: one version and one build number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    /// The version players see, three numbers such as `1.2.0`.
    pub version: String,
    /// Higher for every upload to a store, and the same on every platform.
    pub build: u32,
    /// Whether files for a store must be signed with the owner's credentials.
    pub signed: bool,
}

/// Something this machine lacks, and what to do about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Need {
    pub what: String,
    pub fix: String,
}

impl Need {
    pub fn new(what: impl Into<String>, fix: impl Into<String>) -> Need {
        Need {
            what: what.into(),
            fix: fix.into(),
        }
    }
}

/// Whether a built file is signed for its store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signing {
    /// The platform has no signing, as a web page has none.
    NotNeeded,
    Signed,
    Unsigned,
}

/// One file or folder a builder made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Artifact {
    /// Relative to the folder [`Builder::build`] was given.
    pub path: PathBuf,
    /// What it is, such as `site`, `ipa` or `aab`.
    pub kind: String,
    pub signing: Signing,
}

impl Artifact {
    pub fn new(path: impl Into<PathBuf>, kind: impl Into<String>, signing: Signing) -> Artifact {
        Artifact {
            path: path.into(),
            kind: kind.into(),
            signing,
        }
    }
}

/// Packages a game for one platform. It packages only: the game must already compile and run there.
pub trait Builder {
    /// The platform's name on the command line and in the output: a lowercase letter, then lowercase letters, digits
    /// or `-`.
    fn platform(&self) -> &str;
    /// Everything this machine lacks to build and sign the game. It builds nothing and changes no file.
    fn needs(&self, game: &GameInfo, release: &Release) -> Vec<Need>;
    /// Writes the platform's project into the game's repository, or brings it up to date. A second run changes nothing.
    fn prepare(&self, game: &GameInfo, release: &Release) -> Result<()>;
    /// Builds into `out`, an existing empty folder, and says what it made there.
    fn build(&self, game: &GameInfo, release: &Release, out: &Path) -> Result<Vec<Artifact>>;
}
