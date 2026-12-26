//! The web builder: a game as a folder any web server can serve, holding the page, the JavaScript glue, the wasm module
//! and `version.json`.
//!
//! A game with a `<game>_web` crate (see "A game in its own repository" in the guide) is built from that crate and its
//! `web/` folder. Any other game gets a wrapper in `web/<Name>/`: `rust/` is generated and `page/` is written once and
//! then the game's own. The wrapper reads four keys under `[package.metadata.linterna]`:
//!
//! - `web_game`: the type that implements `Game`, from the crate's root (default `CoinRush` for `coin_rush`).
//! - `web_player`: `"plain"` (the default), `"saves"` for a `SaveGame`, or `"shell"` for a game played in a `Shell`.
//! - `web_sounds`: the function that returns the game's sounds, such as `"sounds::sounds"`; silent when unset.
//! - `web_features`: the game's own features to turn on, such as `["audio"]`. Its default features are off in the browser,
//!   as they open a window.
//!
//! Three more say how the site is packaged, for every game ([`package`]): `web_precompress`, `web_zip` and `web_portal`.
#![forbid(unsafe_code)]

pub mod package;
pub mod wrapper;

use anyhow::{Context, Result, ensure};
use builders::{Artifact, Builder, GameInfo, Need, Release, tools};
use devtools::web::{TARGET, WebBuild};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Builds a game for the browser.
#[derive(Clone, Copy, Debug, Default)]
pub struct Web;

/// Where a game's module and page come from.
struct Source {
    /// The workspace the web package is in.
    root: PathBuf,
    package: String,
    page: PathBuf,
    generated: bool,
}

fn source(game: &GameInfo) -> Source {
    let package = format!("{}_web", game.package);
    match GameInfo::load(&game.root, &package) {
        Ok(own) => Source {
            root: game.root.clone(),
            package,
            page: own.dir.join("web"),
            generated: false,
        },
        Err(_) => {
            let dir = game.root.join("web").join(game.name());
            Source {
                root: dir.join("rust"),
                package,
                page: dir.join("page"),
                generated: true,
            }
        }
    }
}

impl Builder for Web {
    fn platform(&self) -> &str {
        "web"
    }

    fn needs(&self, game: &GameInfo, _: &Release) -> Vec<Need> {
        let mut needs: Vec<Need> = tools::rust_target(&game.root, TARGET).into_iter().collect();
        let source = source(game);
        if source.generated && !wrapper::config(game).is_file() {
            needs.push(Need::new(
                format!("The game's config file, {}", wrapper::config(game).display()),
                "Write the game's default config there as JSON; the browser starts the game from it.",
            ));
        }
        if !source.generated && !source.page.join("index.html").is_file() {
            needs.push(Need::new(
                format!("The page web/index.html in {}", source.package),
                "Add the page that starts the game.",
            ));
        }
        if let Err(err) = package::parse_options(game) {
            needs.push(Need::new(
                err.to_string(),
                "Correct it under [package.metadata.linterna] in the game's manifest.",
            ));
        }
        needs
    }

    fn prepare(&self, game: &GameInfo, _: &Release) -> Result<()> {
        package::parse_options(game)?;
        let source = source(game);
        if source.generated {
            wrapper::write(game, &source.root, &source.page)?;
        }
        Ok(())
    }

    fn build(&self, game: &GameInfo, release: &Release, out: &Path) -> Result<Vec<Artifact>> {
        package::parse_options(game)?;
        let source = source(game);
        if source.generated {
            complete_lock(&source.root)?;
        }
        let site = out.join("site");
        let build = WebBuild {
            package: &source.package,
            features: None,
            pages: &[],
            out: &site,
        };
        devtools::web::build(&source.root, &build)?;
        stage_videos(game, &site)?;
        finish_site(&source.page, &site, release)?;
        package::package_site(game, release, &site, out)
    }
}

/// Copies the clips the game's `assets.json` lists into `site/videos/`, where its page fetches them.
pub fn stage_videos(game: &GameInfo, site: &Path) -> Result<()> {
    devtools::assets::copy_videos_in(&game.dir, &site.join("videos"))?;
    Ok(())
}

/// Turns the built module in `site` into the folder players get: refuses one with the pretend store, then adds the
/// game's page and `version.json`.
pub fn finish_site(page: &Path, site: &Path, release: &Release) -> Result<()> {
    devtools::web::refuse_pretend_store(site)?;
    copy_folder(page, site)?;
    let version = serde_json::json!({"version": release.version, "build": release.build});
    fs::write(site.join("version.json"), format!("{version}\n"))?;
    Ok(())
}

/// Lets cargo add what the wrapper needs beyond the game's own `Cargo.lock`, which the build reads the version of the
/// wasm-bindgen tool from.
fn complete_lock(root: &Path) -> Result<()> {
    let status = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .current_dir(root)
        .args(["metadata", "--format-version", "1"])
        .stdout(Stdio::null())
        .status()
        .context("could not start cargo")?;
    ensure!(
        status.success(),
        "cargo could not resolve {}",
        root.display()
    );
    Ok(())
}

fn copy_folder(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from).with_context(|| format!("reading {}", from.display()))? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_folder(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target)
                .with_context(|| format!("copying {}", entry.path().display()))?;
        }
    }
    Ok(())
}
