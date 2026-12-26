//! The generated Playdate project `playdate/<Name>/`: a Rust `staticlib` wrapper crate calling
//! `playdate::PlaydatePlayer`, the Playdate C SDK shim, and `source/pdxinfo`.

use anyhow::{Context, Result, bail, ensure};
use builders::{GameInfo, Release};
use serde_json::Value;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

const SHIM_C: &str = include_str!("../assets/pd_shim.c");
const MANIFEST: &str = include_str!("../assets/wrapper_cargo.toml.tmpl");
const LIB: &str = include_str!("../assets/wrapper_lib.tmpl");

/// Target Playdate runtime environment selected by `playdate_target`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaydateTarget {
    Simulator,
    Device,
}

impl PlaydateTarget {
    /// Canonical metadata name (`"simulator"` or `"device"`).
    pub fn as_str(self) -> &'static str {
        match self {
            PlaydateTarget::Simulator => "simulator",
            PlaydateTarget::Device => "device",
        }
    }
}

/// Validated `[package.metadata.linterna]` settings for Playdate packaging.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaydateConfig {
    pub game_type: String,
    pub features: Vec<String>,
    pub dither: &'static str,
    pub threshold: u8,
    pub crank: &'static str,
    pub fps: u32,
    pub contrast: i16,
    pub invert: bool,
    pub author: String,
    pub description: String,
    pub bundle_id: String,
    pub target: PlaydateTarget,
}

impl PlaydateConfig {
    /// Parses and validates all `playdate_*` settings from `game`'s manifest metadata.
    pub fn from_game(game: &GameInfo) -> Result<PlaydateConfig> {
        let dither = match text(game, "playdate_dither")?.unwrap_or("bayer") {
            "bayer" => "bayer",
            "atkinson" => "atkinson",
            "threshold" => "threshold",
            v => bail!("playdate_dither must be bayer, atkinson, or threshold, not {v:?}"),
        };
        let crank = match text(game, "playdate_crank")?.unwrap_or("vertical") {
            "vertical" => "Vertical",
            "horizontal" => "Horizontal",
            "aim" => "Aim",
            "wheel" => "Wheel",
            "off" => "Off",
            v => bail!("playdate_crank must be vertical/horizontal/aim/wheel/off, not {v:?}"),
        };
        let target = match text(game, "playdate_target")?.unwrap_or("simulator") {
            "simulator" => PlaydateTarget::Simulator,
            "device" => PlaydateTarget::Device,
            v => bail!("playdate_target must be \"simulator\" or \"device\", not {v:?}"),
        };
        let invert = match game.setting("playdate_invert") {
            None => false,
            Some(v) => v.as_bool().context("playdate_invert must be a boolean")?,
        };
        let bundle_id = match text(game, "playdate_bundle_id")? {
            Some(id) => id.to_owned(),
            None => format!("dev.seriousbusiness.{}", game.package),
        };
        let ok_seg = |s: &str| {
            s.starts_with(|c: char| c.is_ascii_alphabetic())
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_-".contains(c))
        };
        ensure!(
            bundle_id.split('.').count() >= 2 && bundle_id.split('.').all(ok_seg),
            "playdate_bundle_id must be reverse-DNS, not {bundle_id:?}"
        );
        Ok(PlaydateConfig {
            game_type: rust_path(game, "playdate_game")?.map_or_else(|| game.name(), str::to_owned),
            features: parse_features(game)?,
            dither,
            threshold: int_range(game, "playdate_threshold", 128, 0, 255)? as u8,
            crank,
            fps: int_range(game, "playdate_fps", 50, 1, 50)? as u32,
            contrast: int_range(game, "playdate_contrast", 0, -100, 100)? as i16,
            invert,
            author: single_line(game, "playdate_author", "Linterna")?,
            description: single_line(game, "playdate_description", &game.display_name)?,
            bundle_id,
            target,
        })
    }
}

/// The game's default JSON config embedded into the Playdate wrapper.
pub fn config_path(game: &GameInfo) -> PathBuf {
    game.dir.join(format!("{}.json", game.package))
}

/// The generated Playdate project folder `playdate/<Name>` inside `game.root`.
pub fn project_dir(game: &GameInfo) -> PathBuf {
    game.root.join("playdate").join(game.name())
}

/// Writes the Playdate wrapper crate, C shim, and `source/pdxinfo` into `dir`.
pub fn write(game: &GameInfo, release: &Release, dir: &Path) -> Result<()> {
    let cfg = PlaydateConfig::from_game(game)?;
    let (rust, (eng, src)) = (dir.join("rust"), engine(game)?);
    for sub in ["rust/src", "c", "source"] {
        fs::create_dir_all(dir.join(sub))?;
    }
    let pd_path = match src {
        None => relative(&rust, eng.parent().context("linterna has no parent")?)?.join("playdate"),
        Some(_) => PathBuf::new(),
    };
    let pd_dep = engine_dependency("playdate", src.as_deref(), &pd_path)?;
    let feat = if cfg.features.is_empty() {
        String::new()
    } else {
        let q: Vec<_> = cfg.features.iter().map(|f| format!("{f:?}")).collect();
        format!(", features = [{}]", q.join(", "))
    };
    let rel_g = relative(&rust, &game.dir)?;
    let pkg = &game.package;
    let game_dep = format!(
        "{pkg} = {{ path = {:?}, default-features = false{feat} }}",
        slashes(&rel_g)
    );
    let cfg_rel = Path::new("..").join(&rel_g).join(format!("{pkg}.json"));
    let dither = match cfg.dither {
        "bayer" => "Dither::Bayer4x4".into(),
        "atkinson" => "Dither::Atkinson".into(),
        _ => format!("Dither::Threshold({})", cfg.threshold),
    };
    let ty = format!("{}::{}", pkg.replace('-', "_"), cfg.game_type);
    let manifest = MANIFEST
        .replace("{PACKAGE}", pkg)
        .replace("{GAME}", &game_dep)
        .replace("{PLAYDATE}", &pd_dep);
    let lib = fill(
        LIB,
        &[
            ("{PACKAGE}", pkg),
            ("{CONFIG}", &slashes(&cfg_rel)),
            ("{TYPE}", &ty),
            ("{DITHER}", &dither),
            ("{CONTRAST}", &cfg.contrast.to_string()),
            ("{INVERT}", &cfg.invert.to_string()),
            ("{CRANK}", cfg.crank),
            ("{FPS}", &cfg.fps.to_string()),
        ],
    );
    let pdxinfo = format!(
        "name={}\nauthor={}\ndescription={}\nbundleID={}\nversion={}\nbuildNumber={}\n",
        game.display_name,
        cfg.author,
        cfg.description,
        cfg.bundle_id,
        release.version,
        release.build
    );
    for (p, body) in [
        ("rust/Cargo.toml", manifest.as_str()),
        ("rust/src/lib.rs", lib.as_str()),
        ("rust/.gitignore", "/target\n/Cargo.lock\n"),
        ("c/pd_shim.c", SHIM_C),
        ("source/pdxinfo", pdxinfo.as_str()),
    ] {
        fs::write(dir.join(p), body)?;
    }
    let lock = game.root.join("Cargo.lock");
    if lock.is_file() {
        fs::copy(&lock, rust.join("Cargo.lock"))?;
    }
    Ok(())
}

/// The manifest line for the engine's crate `name`, from the same place as the game's own engine.
pub fn engine_dependency(name: &str, source: Option<&str>, path: &Path) -> Result<String> {
    let place = devtools::engine_source::keys(source, &slashes(path))?;
    Ok(format!("{name} = {{ {place}, default-features = false }}"))
}

fn fill(template: &str, pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .fold(template.to_owned(), |s, (k, v)| s.replace(k, v))
}

fn text<'a>(game: &'a GameInfo, key: &str) -> Result<Option<&'a str>> {
    game.setting(key)
        .map(|v| v.as_str().with_context(|| format!("{key} must be text")))
        .transpose()
}

fn int_range(game: &GameInfo, key: &str, def: i64, lo: i64, hi: i64) -> Result<i64> {
    let Some(v) = game.setting(key) else {
        return Ok(def);
    };
    v.as_i64()
        .filter(|n| (lo..=hi).contains(n))
        .with_context(|| format!("{key} must be {lo}..={hi}, not {v}"))
}

fn single_line(game: &GameInfo, key: &str, def: &str) -> Result<String> {
    let Some(val) = text(game, key)? else {
        return Ok(def.to_owned());
    };
    ensure!(
        !val.trim().is_empty() && !val.contains(['\r', '\n']),
        "{key} must be single-line text, not {val:?}"
    );
    Ok(val.to_owned())
}

fn parse_features(game: &GameInfo) -> Result<Vec<String>> {
    let Some(val) = game.setting("playdate_features") else {
        return Ok(Vec::new());
    };
    let odd = |c: char| !(c.is_ascii_alphanumeric() || "_-+.".contains(c));
    let item = |v: &Value| {
        v.as_str()
            .filter(|n| !n.is_empty() && !n.contains(odd))
            .map(str::to_owned)
    };
    val.as_array()
        .and_then(|all| all.iter().map(item).collect::<Option<Vec<_>>>())
        .with_context(|| format!("playdate_features must be a list of feature names, not {val}"))
}

fn rust_path<'a>(game: &'a GameInfo, key: &str) -> Result<Option<&'a str>> {
    let path = text(game, key)?;
    let word = |w: &str| {
        w.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && w.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    ensure!(
        path.is_none_or(|p| p.split("::").all(word)),
        "{key} must be a Rust path, not {path:?}"
    );
    Ok(path)
}

fn engine(game: &GameInfo) -> Result<(PathBuf, Option<String>)> {
    let out = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .current_dir(&game.root)
        .args(["metadata", "--format-version", "1"])
        .stderr(Stdio::inherit())
        .output()
        .context("could not start cargo")?;
    ensure!(
        out.status.success(),
        "cargo metadata failed ({})",
        out.status
    );
    let meta: Value = serde_json::from_slice(&out.stdout)?;
    let pkg = meta["packages"]
        .as_array()
        .and_then(|all| all.iter().find(|p| p["name"] == "linterna"))
        .with_context(|| format!("{} does not depend on linterna", game.package))?;
    let dir = pkg["manifest_path"]
        .as_str()
        .and_then(|p| Path::new(p).parent())
        .context("linterna has no folder")?;
    Ok((dir.to_path_buf(), pkg["source"].as_str().map(String::from)))
}

fn relative(from: &Path, to: &Path) -> Result<PathBuf> {
    let real = |p: &Path| fs::canonicalize(p).with_context(|| format!("finding {}", p.display()));
    let (from, to) = (real(from)?, real(to)?);
    let (a, b): (Vec<Component>, Vec<Component>) =
        (from.components().collect(), to.components().collect());
    let shared = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    Ok(std::iter::repeat_n(Component::ParentDir, a.len() - shared)
        .chain(b[shared..].iter().copied())
        .collect())
}

fn slashes(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}
