//! `cargo xtask web`: builds the browser versions of the games into `dist/web/<game>/`, Juice lab's, Knockabout's
//! and Teatime's included. `cargo xtask web <game>` builds one game with a module carrying only that game's code and assets.

use anyhow::{Context, bail};
use std::path::Path;
use std::process::Command;

/// The demo page, written next to the generated JavaScript and wasm.
const PAGE: &str = include_str!("../assets/pong.html");
const LANTERN_PAGE: &str = include_str!("../assets/lantern.html");
const PLAYGROUND_PAGE: &str = include_str!("../assets/playground.html");
const WICKWOOD_PAGE: &str = include_str!("../assets/wickwood.html");
/// Wickwood's canvas and Play button alone, for the devlog to frame.
const WICKWOOD_EMBED: &str = include_str!("../assets/wickwood-embed.html");
/// The script both Wickwood pages share: it loads the module when Play is pressed.
const WICKWOOD_SCRIPT: &str = include_str!("../assets/wickwood.js");
/// Juice lab's page: the canvas, a Play button and the keys.
const JUICE_PAGE: &str = include_str!("../assets/juice.html");
/// Knockabout's page: the canvas, a Play button (whose click also starts the sound) and both players' keys.
const KNOCKABOUT_PAGE: &str = include_str!("../assets/knockabout.html");
/// Teatime's page: the canvas, a Play button, the keys and a captions switch.
const TEATIME_PAGE: &str = include_str!("../assets/teatime.html");
/// Teatime's canvas and Play button alone, for the devlog to frame.
const TEATIME_EMBED: &str = include_str!("../assets/teatime-embed.html");
/// The script both Teatime pages share: it loads the module when Play is pressed and turns captions on.
const TEATIME_SCRIPT: &str = include_str!("../assets/teatime.js");
const TARGET: &str = "wasm32-unknown-unknown";
/// The name of the generated module files: `linterna_web.js` and `linterna_web_bg.wasm`.
const OUT_NAME: &str = "linterna_web";
pub(crate) const OUTPUT_FILES: [&str; 3] =
    ["index.html", "linterna_web.js", "linterna_web_bg.wasm"];

pub fn page() -> &'static str {
    PAGE
}

pub fn lantern_page() -> &'static str {
    LANTERN_PAGE
}

pub fn playground_page() -> &'static str {
    PLAYGROUND_PAGE
}

pub fn wickwood_page() -> &'static str {
    WICKWOOD_PAGE
}

pub fn wickwood_embed() -> &'static str {
    WICKWOOD_EMBED
}

pub fn wickwood_script() -> &'static str {
    WICKWOOD_SCRIPT
}

pub fn juice_page() -> &'static str {
    JUICE_PAGE
}

pub fn knockabout_page() -> &'static str {
    KNOCKABOUT_PAGE
}

pub fn teatime_page() -> &'static str {
    TEATIME_PAGE
}

pub fn teatime_embed() -> &'static str {
    TEATIME_EMBED
}

pub fn teatime_script() -> &'static str {
    TEATIME_SCRIPT
}

/// The version of `package` in the text of a `Cargo.lock`.
pub fn locked_version(lock: &str, package: &str) -> Option<String> {
    let header = format!("name = \"{package}\"");
    let rest = lock
        .split("[[package]]")
        .find(|p| p.lines().any(|l| l == header))?;
    let line = rest.lines().find(|l| l.starts_with("version = "))?;
    Some(
        line.trim_start_matches("version = ")
            .trim_matches('"')
            .to_string(),
    )
}

/// Checks the output of `wasm-bindgen --version` against the locked crate version: the tool and the library must match
/// exactly or the generated glue cannot talk to the wasm.
pub fn check_bindgen_version(tool_output: &str, locked: &str) -> anyhow::Result<()> {
    let found = tool_output.split_whitespace().nth(1).unwrap_or("");
    if found != locked {
        bail!(
            "wasm-bindgen is {found:?} but Cargo.lock has wasm-bindgen {locked}; run `cargo install wasm-bindgen-cli --locked --version {locked}`"
        );
    }
    Ok(())
}

/// The `cargo` arguments that install the wasm-bindgen tool matching the locked library, given the output of
/// `wasm-bindgen --version` (`None` when it is not installed); `None` when the installed tool already matches.
pub fn bindgen_install_args(tool_output: Option<&str>, locked: &str) -> Option<Vec<String>> {
    if tool_output.is_some_and(|out| check_bindgen_version(out, locked).is_ok()) {
        return None;
    }
    let args = [
        "install",
        "wasm-bindgen-cli",
        "--locked",
        "--version",
        locked,
    ];
    Some(args.map(String::from).into())
}

/// The output of `wasm-bindgen --version`, or `None` when it does not run.
fn bindgen_version() -> Option<String> {
    let out = Command::new("wasm-bindgen")
        .arg("--version")
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Makes sure the wasm-bindgen tool matches the version in `Cargo.lock`, installing that version with `cargo install`
/// when it is missing or another version.
fn ensure_bindgen(root: &Path) -> anyhow::Result<()> {
    let lock = std::fs::read_to_string(root.join("Cargo.lock")).context("reading Cargo.lock")?;
    let locked =
        locked_version(&lock, "wasm-bindgen").context("wasm-bindgen is not in Cargo.lock")?;
    let found = bindgen_version();
    if let Some(args) = bindgen_install_args(found.as_deref(), &locked) {
        println!(
            "wasm-bindgen {locked} is needed (found {}); running `cargo {}`",
            found.as_deref().map_or("none", str::trim),
            args.join(" ")
        );
        let mut cargo = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
        run(cargo.args(&args), &format!("`cargo {}`", args.join(" ")))?;
    }
    let found = bindgen_version().context("wasm-bindgen does not run after installing it")?;
    check_bindgen_version(&found, &locked)
}

fn run(cmd: &mut Command, what: &str) -> anyhow::Result<()> {
    let status = cmd
        .status()
        .with_context(|| format!("could not start {what}"))?;
    if !status.success() {
        bail!("{what} failed");
    }
    Ok(())
}

/// Bytes after compressing `path` with `tool` (`gzip -9` or `brotli`), or `None` when the tool is not installed.
fn compressed_size(tool: &str, args: &[&str], path: &Path) -> Option<usize> {
    let out = Command::new(tool).args(args).arg(path).output().ok()?;
    out.status.success().then_some(out.stdout.len())
}

/// A browser game: its name (the `web` crate's feature for it and its folder `dist/web/<name>/`) and the files its
/// folder gets besides the module, by name.
#[derive(Debug)]
pub struct WebGame {
    pub name: &'static str,
    pub files: &'static [(&'static str, &'static str)],
}

/// Every browser game `cargo xtask web` builds.
pub static GAMES: [WebGame; 8] = [
    WebGame {
        name: "pong",
        files: &[("index.html", PAGE)],
    },
    WebGame {
        name: "lantern",
        files: &[("index.html", LANTERN_PAGE)],
    },
    WebGame {
        name: "survival",
        files: &[],
    },
    WebGame {
        name: "playground",
        files: &[("index.html", PLAYGROUND_PAGE)],
    },
    WebGame {
        name: "wickwood",
        files: &[
            ("index.html", WICKWOOD_PAGE),
            ("embed.html", WICKWOOD_EMBED),
            ("play.js", WICKWOOD_SCRIPT),
        ],
    },
    WebGame {
        name: "juice",
        files: &[("index.html", JUICE_PAGE)],
    },
    WebGame {
        name: "knockabout",
        files: &[("index.html", KNOCKABOUT_PAGE)],
    },
    WebGame {
        name: "teatime",
        files: &[
            ("index.html", TEATIME_PAGE),
            ("embed.html", TEATIME_EMBED),
            ("play.js", TEATIME_SCRIPT),
        ],
    },
];

/// The browser game called `name`, or an error naming the choices.
pub fn game(name: &str) -> anyhow::Result<&'static WebGame> {
    GAMES.iter().find(|g| g.name == name).with_context(|| {
        let names: Vec<&str> = GAMES.iter().map(|g| g.name).collect();
        format!(
            "no browser game {name:?}; choose one of {}",
            names.join(", ")
        )
    })
}

/// The `cargo` arguments that build the wasm module: with every game (the `web` crate's default features), or with
/// only `game`'s code and assets.
pub fn cargo_args(game: Option<&str>) -> Vec<String> {
    let mut args: Vec<String> = [
        "rustc",
        "-p",
        "web",
        "--lib",
        "--release",
        "--target",
        TARGET,
        "--crate-type",
        "cdylib",
    ]
    .map(String::from)
    .into();
    if let Some(game) = game {
        args.extend(["--no-default-features", "--features", game].map(String::from));
    }
    args
}

/// Builds the wasm module (every game, or only `game`) and runs wasm-bindgen on it into `out_dir`.
fn module(root: &Path, game: Option<&str>, out_dir: &Path) -> anyhow::Result<()> {
    ensure_bindgen(root)?;
    // Size-oriented release settings for this build only; the workspace manifest is not touched.
    let mut cargo = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    cargo
        .current_dir(root)
        // `cargo rustc --crate-type cdylib` makes the wasm module without a `[lib]` section in the crate's manifest.
        .args(cargo_args(game))
        .env("CARGO_PROFILE_RELEASE_OPT_LEVEL", "s")
        .env("CARGO_PROFILE_RELEASE_LTO", "true")
        .env("CARGO_PROFILE_RELEASE_CODEGEN_UNITS", "1")
        .env("CARGO_PROFILE_RELEASE_STRIP", "debuginfo");
    run(
        &mut cargo,
        &format!(
            "`cargo {}` (is the target installed? `rustup target add {TARGET}`)",
            cargo_args(game).join(" ")
        ),
    )?;
    std::fs::create_dir_all(out_dir)?;
    let mut bindgen = Command::new("wasm-bindgen");
    bindgen
        .current_dir(root)
        .args([
            "--target",
            "web",
            "--no-typescript",
            "--out-name",
            OUT_NAME,
            "--out-dir",
        ])
        .arg(out_dir)
        .arg(root.join(format!("target/{TARGET}/release/web.wasm")));
    run(&mut bindgen, "wasm-bindgen")
}

/// Writes `game`'s own files into its folder.
fn pages(game: &WebGame, dir: &Path) -> anyhow::Result<()> {
    for (name, text) in game.files {
        std::fs::write(dir.join(name), text)?;
    }
    Ok(())
}

/// Prints the module's size in `dir`, raw and compressed.
fn report(dir: &Path) -> anyhow::Result<()> {
    let wasm = dir.join(OUTPUT_FILES[2]);
    let raw = std::fs::metadata(&wasm)?.len();
    let gzip = compressed_size("gzip", &["-9", "-c"], &wasm);
    let brotli = compressed_size("brotli", &["-q", "11", "-c"], &wasm);
    println!(
        "wrote {} (wasm {raw} bytes, gzip {}, brotli {})",
        dir.display(),
        gzip.map_or("n/a".into(), |n| n.to_string()),
        brotli.map_or("n/a".into(), |n| n.to_string())
    );
    Ok(())
}

/// `cargo xtask web <game>`: one game's folder, `dist/web/<game>/`, with a module carrying only that game.
pub fn build_game(root: &Path, name: &str) -> anyhow::Result<()> {
    let game = game(name)?;
    let dir = root.join("dist/web").join(game.name);
    module(root, Some(game.name), &dir)?;
    pages(game, &dir)?;
    report(&dir)
}

/// `cargo xtask web`: every game's folder, all sharing one module that carries every game (quicker to build than one
/// module per game, but each page downloads every game).
pub fn build(root: &Path) -> anyhow::Result<()> {
    let out_dir = root.join("dist/web/pong");
    module(root, None, &out_dir)?;
    let [_, js, wasm] = OUTPUT_FILES;
    for game in &GAMES {
        let dir = root.join("dist/web").join(game.name);
        if game.files.is_empty() {
            continue;
        }
        if dir != out_dir {
            std::fs::create_dir_all(&dir)?;
            for file in [js, wasm] {
                std::fs::copy(out_dir.join(file), dir.join(file))?;
            }
        }
        pages(game, &dir)?;
        println!("wrote {}", dir.display());
    }
    report(&out_dir)
}
