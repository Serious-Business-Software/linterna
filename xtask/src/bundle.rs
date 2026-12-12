//! Package a Linterna game as a macOS app or a browser site.

use crate::web;
use anyhow::{Context, Result, bail};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::str::FromStr;

const MACOS_MIN_VERSION: &str = "13.0";
const WEB_README: &str = "# Serving the game\n\n\
    Serve this directory over HTTP(S) and open `index.html` through the server. \
    Configure the server to send `.wasm` files with `Content-Type: application/wasm`. \
    Keep `index.html`, the JavaScript module, and the wasm file together.\n";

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

    fn name(self) -> &'static str {
        match self {
            Self::Pong => "Pong",
            Self::Lantern => "Lantern",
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

fn mac_bundle(game: Game) -> PathBuf {
    Path::new("dist/mac").join(format!("{}.app", game.name()))
}

fn mac_paths(game: Game) -> [PathBuf; 3] {
    let contents = mac_bundle(game).join("Contents");
    [
        contents.join("MacOS").join(game.slug()),
        contents.join("Info.plist"),
        contents.join("Resources"),
    ]
}

fn web_bundle(game: Game) -> PathBuf {
    Path::new("dist/web-bundle").join(game.slug())
}

const WEB_FILES: [&str; 4] = {
    let [index, js, wasm] = web::OUTPUT_FILES;
    [index, js, wasm, "README.md"]
};

/// The bundle's file paths relative to the workspace root, including the macOS resource directory.
pub fn bundle_paths(game: Game, target: Target) -> Vec<PathBuf> {
    match target {
        Target::Mac => mac_paths(game).into(),
        Target::Web => {
            let dir = web_bundle(game);
            WEB_FILES.map(|file| dir.join(file)).into()
        }
    }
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

fn build_mac(root: &Path, game: Game) -> Result<()> {
    if !cfg!(target_os = "macos") {
        bail!("bundling for macOS requires a macOS host");
    }
    let binary = build_linterna(root)?;
    let [executable, plist, resources] = mac_paths(game).map(|path| root.join(path));
    let identifier = bundle_identifier(game.name()).context("game has no bundle identifier")?;
    let info = InfoPlist {
        name: game.name(),
        identifier: &identifier,
        executable: game.slug(),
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
    println!("wrote {}", root.join(mac_bundle(game)).display());
    println!(
        "Distribution signing and notarization require the owner's certificates and were skipped."
    );
    Ok(())
}

fn build_web(root: &Path, game: Game) -> Result<()> {
    web::build_game(root, game.slug())?;
    let source = root.join("dist/web").join(game.slug());
    let destination = root.join(web_bundle(game));
    let [index, js, wasm, readme] = WEB_FILES;
    fs::create_dir_all(&destination)?;
    for file in [index, js, wasm] {
        fs::copy(source.join(file), destination.join(file))
            .with_context(|| format!("copying {file} from {}", source.display()))?;
    }
    fs::write(destination.join(readme), WEB_README)?;
    println!("wrote {}", destination.display());
    Ok(())
}

pub fn build(root: &Path, game: Game, target: Target) -> Result<()> {
    match target {
        Target::Mac => build_mac(root, game),
        Target::Web => build_web(root, game),
    }
}
