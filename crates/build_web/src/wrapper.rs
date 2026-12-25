//! The web project of a game with no web crate of its own: `web/<Name>/rust/`, a crate that registers the game with the
//! engine's web player, and `web/<Name>/page/`.

use anyhow::{Context, Result, bail, ensure};
use builders::GameInfo;
use serde_json::Value;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

const PAGE: &str = include_str!("../assets/index.html");

const MANIFEST: &str =
    "# The browser build of {PACKAGE}, written by `cargo xtask release`; a release writes it again.
[package]
name = \"{PACKAGE}_web\"
version = \"0.0.0\"
edition = \"2024\"
publish = false

[dependencies]
{GAME}
{WEB}
wasm-bindgen = \"0.2\"

# A crate of its own, so the game's repository does not have to list it.
[workspace]
";

const LIB: &str =
    "//! Registers {PACKAGE} with Linterna's web player, written by `cargo xtask release`.
#![forbid(unsafe_code)]

use wasm_bindgen::prelude::wasm_bindgen;

const CONFIG: &str = include_str!(\"{CONFIG}\");

#[wasm_bindgen(start)]
pub fn register() {
    web::register(web::GameEntry::{NEW}::<{TYPE}>(\"{PACKAGE}\", CONFIG){SOUNDS});
}
";

/// The game's default config, which the browser cannot read from the game's folder at run time.
pub fn config(game: &GameInfo) -> PathBuf {
    game.dir.join(format!("{}.json", game.package))
}

/// Writes the wrapper crate into `rust` and, if there is none yet, the page into `page`.
pub fn write(game: &GameInfo, rust: &Path, page: &Path) -> Result<()> {
    let ident = game.package.replace('-', "_");
    let new = match text(game, "web_player")?.unwrap_or("plain") {
        "plain" => "new",
        "saves" => "with_saves",
        "shell" => "shell",
        other => bail!("web_player must be \"plain\", \"saves\" or \"shell\", not {other:?}"),
    };
    let name = game.name();
    let type_name = rust_path(game, "web_game")?.unwrap_or(&name);
    let sounds = rust_path(game, "web_sounds")?.map_or(String::new(), |path| {
        format!(".sounds(|backend| {ident}::{path}().player(backend))")
    });
    let (engine, source, draws_3d) = engine(game)?;
    fs::create_dir_all(rust.join("src"))?;
    let mut web = engine_dependency(
        "web",
        source.as_deref(),
        &relative(rust, &engine.join("../web"))?,
    )?;
    if draws_3d {
        web = web.replace(" }", ", features = [\"d3\"] }");
    }
    let depend = format!(
        "{} = {{ path = {:?}, default-features = false{} }}",
        game.package,
        slashes(&relative(rust, &game.dir)?),
        features(game)?
    );
    let fill = |template: &str| {
        template
            .replace("{PACKAGE}", &game.package)
            .replace("{DISPLAY}", &game.display_name)
    };
    let config = Path::new("..").join(relative(rust, &game.dir)?);
    let config = config.join(format!("{}.json", game.package));
    let lib = fill(LIB)
        .replace("{CONFIG}", &slashes(&config))
        .replace("{NEW}", new)
        .replace("{TYPE}", &format!("{ident}::{type_name}"))
        .replace("{SOUNDS}", &sounds);
    let manifest = fill(MANIFEST)
        .replace("{GAME}", &depend)
        .replace("{WEB}", &web);
    fs::write(rust.join("Cargo.toml"), manifest)?;
    fs::write(rust.join("src/lib.rs"), lib)?;
    fs::write(rust.join(".gitignore"), "/target\n/Cargo.lock\n")?;
    let lock = game.root.join("Cargo.lock");
    if lock.is_file() {
        fs::copy(&lock, rust.join("Cargo.lock"))?;
    }
    let index = page.join("index.html");
    if !index.exists() {
        fs::create_dir_all(page)?;
        fs::write(&index, fill(PAGE))?;
    }
    Ok(())
}

fn text<'a>(game: &'a GameInfo, key: &str) -> Result<Option<&'a str>> {
    let read = |value: &'a Value| {
        value
            .as_str()
            .with_context(|| format!("{key} must be text"))
    };
    game.setting(key).map(read).transpose()
}

/// The game's own features the browser build turns on, as the end of its dependency line.
fn features(game: &GameInfo) -> Result<String> {
    let Some(value) = game.setting("web_features") else {
        return Ok(String::new());
    };
    let odd = |c: char| !(c.is_ascii_alphanumeric() || "_-+.".contains(c));
    let name = |v: &Value| {
        let name = v.as_str().filter(|n| !n.is_empty() && !n.contains(odd));
        name.map(|n| format!("{n:?}"))
    };
    let names = value
        .as_array()
        .and_then(|all| all.iter().map(name).collect::<Option<Vec<_>>>())
        .with_context(|| {
            format!("web_features must be a list of the game's features, not {value}")
        })?;
    Ok(format!(", features = [{}]", names.join(", ")))
}

/// A setting that names something in the game's crate, such as `sounds::sounds`.
fn rust_path<'a>(game: &'a GameInfo, key: &str) -> Result<Option<&'a str>> {
    let path = text(game, key)?;
    let word = |w: &str| {
        w.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && w.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    ensure!(
        path.is_none_or(|p| p.split("::").all(word)),
        "{key} must be a path inside the game's crate such as game::Rush, not {path:?}"
    );
    Ok(path)
}

/// The folder of the `linterna` crate the game uses, where cargo took it from (`None` for a path), and whether the
/// game draws in 3D, which the player needs a feature for.
fn engine(game: &GameInfo) -> Result<(PathBuf, Option<String>, bool)> {
    let output = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .current_dir(&game.root)
        .args(["metadata", "--format-version", "1"])
        .stderr(Stdio::inherit())
        .output()
        .context("could not start cargo")?;
    ensure!(
        output.status.success(),
        "cargo metadata failed ({})",
        output.status
    );
    let metadata: Value = serde_json::from_slice(&output.stdout)?;
    let packages = metadata["packages"].as_array();
    let linterna = packages
        .and_then(|all| all.iter().find(|p| p["name"] == "linterna"))
        .with_context(|| format!("{} does not depend on linterna", game.package))?;
    let manifest = linterna["manifest_path"].as_str().map(Path::new);
    let dir = manifest
        .and_then(Path::parent)
        .context("linterna has no folder")?;
    let own = packages.and_then(|all| all.iter().find(|p| p["name"] == game.package.as_str()));
    Ok((
        dir.to_path_buf(),
        linterna["source"].as_str().map(String::from),
        own.is_some_and(|own| draws_3d(own, game)),
    ))
}

/// Whether the package takes `linterna` with a 3D feature, itself or through one of its `web_features`.
fn draws_3d(package: &Value, game: &GameInfo) -> bool {
    let has = |list: &Value, names: &[&str]| {
        let list = list.as_array().into_iter().flatten();
        list.filter_map(Value::as_str).any(|f| names.contains(&f))
    };
    let depends = package["dependencies"].as_array().into_iter().flatten();
    let web = game.setting("web_features").and_then(Value::as_array);
    depends
        .filter(|d| d["name"] == "linterna" && d["kind"].is_null())
        .any(|d| has(&d["features"], &["d3", "skel3d"]))
        || web.into_iter().flatten().any(|name| {
            let list = &package["features"][name.as_str().unwrap_or_default()];
            has(list, &["linterna/d3", "linterna/skel3d"])
        })
}

/// The manifest line for the engine's crate `name`, from the same place as the game's own engine: `source` as `cargo
/// metadata` gives it, or `path` for an engine used by path. Another place, even at the same commit, would be another
/// `Game` trait to the compiler.
pub fn engine_dependency(name: &str, source: Option<&str>, path: &Path) -> Result<String> {
    let place = devtools::engine_source::keys(source, &slashes(path))?;
    Ok(format!("{name} = {{ {place}, default-features = false }}"))
}

/// `to` as seen from the folder `from`. Both must exist.
fn relative(from: &Path, to: &Path) -> Result<PathBuf> {
    let real = |p: &Path| fs::canonicalize(p).with_context(|| format!("finding {}", p.display()));
    let (from, to) = (real(from)?, real(to)?);
    let (from, to): (Vec<Component>, Vec<Component>) =
        (from.components().collect(), to.components().collect());
    let shared = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let up = std::iter::repeat_n(Component::ParentDir, from.len() - shared);
    Ok(up.chain(to[shared..].iter().copied()).collect())
}

/// A path as manifests and `include_str!` write it on every system.
fn slashes(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}
