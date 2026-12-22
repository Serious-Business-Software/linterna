//! Package a Linterna game as a macOS app or a browser site.

use crate::web;
use anyhow::{Context, Result, bail};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::str::FromStr;

const MACOS_MIN_VERSION: &str = "13.0";
const WEB_README_FILE: &str = "README.md";
const WEB_README: &str = "# Serving the game\n\n\
    Serve this directory over HTTP(S) and open `index.html` through the server. \
    Configure the server to send `.wasm` files with `Content-Type: application/wasm`. \
    Keep all files in this directory together.\n";

struct MacGame {
    slug: &'static str,
    name: &'static str,
}

/// The macOS bundled games, matching `crates/app/src/registry.rs::games()`.
const MAC_GAMES: &[MacGame] = &[
    MacGame {
        slug: "pong",
        name: "Pong",
    },
    MacGame {
        slug: "lantern",
        name: "Lantern",
    },
    MacGame {
        slug: "particles",
        name: "Particles",
    },
];

#[derive(Clone, Copy)]
pub enum Game {
    Pong,
    Lantern,
}

impl Game {
    fn slug(self) -> &'static str {
        match self {
            Self::Pong => "pong",
            Self::Lantern => "lantern",
        }
    }
}

impl FromStr for Game {
    type Err = anyhow::Error;

    fn from_str(name: &str) -> Result<Self> {
        let games = [Self::Pong, Self::Lantern];
        games
            .into_iter()
            .find(|game| game.slug() == name)
            .with_context(|| {
                format!(
                    "unknown game {name:?}; valid games: {}",
                    games.map(Self::slug).join(", ")
                )
            })
    }
}

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Target {
    Mac,
    Web,
}

pub struct InfoPlist<'a> {
    pub name: &'a str,
    pub identifier: &'a str,
    pub executable: &'a str,
    pub version: &'a str,
}

impl InfoPlist<'_> {
    pub fn to_xml(&self) -> String {
        let mut xml = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
             <plist version=\"1.0\">\n<dict>\n",
        );
        for (key, value) in [
            ("CFBundleName", self.name),
            ("CFBundleIdentifier", self.identifier),
            ("CFBundleExecutable", self.executable),
            ("CFBundleShortVersionString", self.version),
            ("CFBundlePackageType", "APPL"),
            ("LSMinimumSystemVersion", MACOS_MIN_VERSION),
        ] {
            let escaped = value
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
                .replace('"', "&quot;")
                .replace('\'', "&apos;");
            xml.push_str(&format!(
                "    <key>{key}</key>\n    <string>{escaped}</string>\n"
            ));
        }
        xml.push_str("    <key>NSHighResolutionCapable</key>\n    <true/>\n</dict>\n</plist>\n");
        xml
    }
}

/// Converts a display name to a bundle identifier, or returns `None` if it has no ASCII letters or digits.
pub fn bundle_identifier(name: &str) -> Option<String> {
    let suffix = name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .to_ascii_lowercase();
    (!suffix.is_empty()).then(|| format!("dev.linterna.{suffix}"))
}

/// The game slugs that can be bundled for `target`.
pub fn valid_games(target: Target) -> Vec<&'static str> {
    match target {
        Target::Mac => MAC_GAMES.iter().map(|game| game.slug).collect(),
        Target::Web => web::GAMES.iter().map(|game| game.name).collect(),
    }
}

fn mac_game(slug: &str) -> Result<&'static MacGame> {
    MAC_GAMES
        .iter()
        .find(|game| game.slug == slug)
        .with_context(|| {
            format!(
                "unknown macOS game {slug:?}; valid games: {}",
                valid_games(Target::Mac).join(", ")
            )
        })
}

fn web_game(slug: &str) -> Result<&'static web::WebGame> {
    web::GAMES
        .iter()
        .find(|game| game.name == slug)
        .with_context(|| {
            format!(
                "unknown web game {slug:?}; valid games: {}",
                valid_games(Target::Web).join(", ")
            )
        })
}

fn mac_bundle(game: &MacGame) -> PathBuf {
    Path::new("dist/mac").join(format!("{}.app", game.name))
}

fn mac_paths(game: &MacGame) -> [PathBuf; 3] {
    let contents = mac_bundle(game).join("Contents");
    [
        contents.join("MacOS").join(game.slug),
        contents.join("Info.plist"),
        contents.join("Resources"),
    ]
}

fn web_bundle(slug: &str) -> PathBuf {
    Path::new("dist/web-bundle").join(slug)
}

fn web_copy_files(game: &web::WebGame) -> Vec<&'static str> {
    let [_, js, wasm] = web::OUTPUT_FILES;
    let mut files: Vec<&'static str> = Vec::with_capacity(game.files.len() + 2);
    for &(file, _) in game.files {
        if !files.contains(&file) {
            files.push(file);
        }
    }
    for file in [js, wasm] {
        if !files.contains(&file) {
            files.push(file);
        }
    }
    files
}

fn web_bundle_files(game: &web::WebGame) -> Vec<&'static str> {
    let mut files = web_copy_files(game);
    if !files.contains(&WEB_README_FILE) {
        files.push(WEB_README_FILE);
    }
    files
}

/// The bundle's file paths relative to the workspace root for `slug` on `target`, including the macOS resource
/// directory.
pub fn bundle_paths_for(slug: &str, target: Target) -> Result<Vec<PathBuf>> {
    match target {
        Target::Mac => Ok(mac_paths(mac_game(slug)?).into()),
        Target::Web => {
            let game = web_game(slug)?;
            let dir = web_bundle(game.name);
            Ok(web_bundle_files(game)
                .into_iter()
                .map(|file| dir.join(file))
                .collect())
        }
    }
}

/// [`bundle_paths_for`] plus the clips the game at `root` packages.
pub fn bundle_paths_in(root: &Path, slug: &str, target: Target) -> Result<Vec<PathBuf>> {
    let mut paths = bundle_paths_for(slug, target)?;
    let (folder, game) = match target {
        Target::Mac => (mac_bundle(mac_game(slug)?).join("Contents/Resources"), slug),
        Target::Web => (web_bundle(slug), web::video_crate(slug)),
    };
    let videos = devtools::assets::game_dir(root, game).join("videos");
    for clip in devtools::assets::video_files(root, game)? {
        paths.push(folder.join("videos").join(clip.strip_prefix(&videos)?));
    }
    Ok(paths)
}

/// The bundle's file paths relative to the workspace root, including the macOS resource directory.
pub fn bundle_paths(game: Game, target: Target) -> Vec<PathBuf> {
    bundle_paths_for(game.slug(), target)
        .expect("every legacy Game variant is valid for macOS and web bundles")
}

fn build_linterna(root: &Path) -> Result<PathBuf> {
    let output = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .current_dir(root)
        .args([
            "build",
            "--locked",
            "--release",
            "--target",
            "host-tuple",
            "-p",
            "app",
            "--bin",
            "linterna",
            "--message-format=json-render-diagnostics",
        ])
        .env("MACOSX_DEPLOYMENT_TARGET", MACOS_MIN_VERSION)
        // The macOS 27 loader rejects stripped proc-macro dylibs with misaligned LINKEDIT data.
        .env("CARGO_PROFILE_RELEASE_STRIP", "none")
        .stderr(Stdio::inherit())
        .output()
        .context("could not start the release build of linterna")?;
    if !output.status.success() {
        bail!("linterna release build failed ({})", output.status);
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .find(|msg| msg["reason"] == "compiler-artifact" && msg["target"]["name"] == "linterna")
        .and_then(|msg| msg["executable"].as_str().map(PathBuf::from))
        .context("Cargo did not report the linterna executable")
}

/// Writes the macOS `.app` bundle for `slug` using the compiled `binary` and returns the `.app` directory.
pub fn write_mac_bundle(root: &Path, slug: &str, binary: &Path) -> Result<PathBuf> {
    let game = mac_game(slug)?;
    let [executable, plist, resources] = mac_paths(game).map(|path| root.join(path));
    let identifier = bundle_identifier(game.name).context("game has no bundle identifier")?;
    let info = InfoPlist {
        name: game.name,
        identifier: &identifier,
        executable: game.slug,
        version: env!("CARGO_PKG_VERSION"),
    };
    fs::create_dir_all(&resources)?;
    fs::create_dir_all(executable.parent().unwrap())?;
    // Install a new executable inode so repeated builds leave any running copy alone.
    let temporary = executable.with_extension(format!("{}.tmp", std::process::id()));
    let copied = fs::copy(binary, &temporary).and_then(|_| fs::rename(&temporary, &executable));
    if copied.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    copied.with_context(|| format!("installing {}", executable.display()))?;
    fs::write(plist, info.to_xml())?;
    devtools::assets::copy_videos(root, game.slug, &resources.join("videos"))?;
    Ok(root.join(mac_bundle(game)))
}

fn build_mac_named(root: &Path, slug: &str) -> Result<()> {
    let game = mac_game(slug)?;
    if !cfg!(target_os = "macos") {
        bail!("bundling for macOS requires a macOS host");
    }
    let binary = build_linterna(root)?;
    let app = write_mac_bundle(root, game.slug, &binary)?;
    println!("wrote {}", app.display());
    println!(
        "Distribution signing and notarization require the owner's certificates and were skipped."
    );
    Ok(())
}

/// Copies the built browser artifacts for `slug` from `dist/web/<slug>` into `dist/web-bundle/<slug>` and writes its
/// README, returning the bundle directory.
pub fn stage_web_bundle(root: &Path, slug: &str) -> Result<PathBuf> {
    let game = web_game(slug)?;
    let source = root.join("dist/web").join(game.name);
    let destination = root.join(web_bundle(game.name));
    fs::create_dir_all(&destination)?;
    let copy_files = web_copy_files(game);
    for &file in &copy_files {
        let dest = destination.join(file);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(source.join(file), &dest)
            .with_context(|| format!("copying {file} from {}", source.display()))?;
    }
    web::write_videos(root, game.name, &destination)?;
    if !copy_files.contains(&WEB_README_FILE) {
        fs::write(destination.join(WEB_README_FILE), WEB_README)?;
    }
    Ok(destination)
}

fn build_web_named(root: &Path, slug: &str) -> Result<()> {
    let game = web_game(slug)?;
    web::build_game(root, game.name, false)?;
    web::refuse_pretend_store(&root.join("dist/web").join(game.name))?;
    let destination = stage_web_bundle(root, game.name)?;
    println!("wrote {}", destination.display());
    Ok(())
}

/// Builds and writes the bundle for `slug` on `target`.
pub fn build_named(root: &Path, slug: &str, target: Target) -> Result<()> {
    match target {
        Target::Mac => build_mac_named(root, slug),
        Target::Web => build_web_named(root, slug),
    }
}

pub fn build(root: &Path, game: Game, target: Target) -> Result<()> {
    build_named(root, game.slug(), target)
}
