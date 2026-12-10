//! `cargo xtask web`: builds the browser versions of the games into `dist/web/<game>/`, Juice lab's and Knockabout's
//! included.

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

pub fn build(root: &Path) -> anyhow::Result<()> {
    let lock = std::fs::read_to_string(root.join("Cargo.lock")).context("reading Cargo.lock")?;
    let locked =
        locked_version(&lock, "wasm-bindgen").context("wasm-bindgen is not in Cargo.lock")?;
    let tool = Command::new("wasm-bindgen")
        .arg("--version")
        .output()
        .context("wasm-bindgen is not installed; run `cargo install wasm-bindgen-cli --locked --version <the version in Cargo.lock>`")?;
    check_bindgen_version(&String::from_utf8_lossy(&tool.stdout), &locked)?;
    // Size-oriented release settings for this build only; the workspace manifest is not touched.
    let mut cargo = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    cargo
        .current_dir(root)
        // `cargo rustc --crate-type cdylib` makes the wasm module without a `[lib]` section in the crate's manifest.
        .args([
            "rustc",
            "-p",
            "web",
            "--lib",
            "--release",
            "--target",
            TARGET,
            "--crate-type",
            "cdylib",
        ])
        .env("CARGO_PROFILE_RELEASE_OPT_LEVEL", "s")
        .env("CARGO_PROFILE_RELEASE_LTO", "true")
        .env("CARGO_PROFILE_RELEASE_CODEGEN_UNITS", "1")
        .env("CARGO_PROFILE_RELEASE_STRIP", "debuginfo");
    run(
        &mut cargo,
        &format!(
            "`cargo rustc -p web --lib --release --target {TARGET} --crate-type cdylib` (is the target installed? `rustup target add {TARGET}`)"
        ),
    )?;
    let out_dir = root.join("dist/web/pong");
    std::fs::create_dir_all(&out_dir)?;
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
        .arg(&out_dir)
        .arg(root.join(format!("target/{TARGET}/release/web.wasm")));
    run(&mut bindgen, "wasm-bindgen")?;
    let [index, js, wasm] = OUTPUT_FILES;
    std::fs::write(out_dir.join(index), PAGE)?;
    // The same module serves both pages: one game per page, picked by `start`.
    let lantern_dir = root.join("dist/web/lantern");
    std::fs::create_dir_all(&lantern_dir)?;
    for file in [js, wasm] {
        std::fs::copy(out_dir.join(file), lantern_dir.join(file))?;
    }
    std::fs::write(lantern_dir.join(index), LANTERN_PAGE)?;
    println!("wrote {}", lantern_dir.display());
    let playground_dir = root.join("dist/web/playground");
    std::fs::create_dir_all(&playground_dir)?;
    for file in [js, wasm] {
        std::fs::copy(out_dir.join(file), playground_dir.join(file))?;
    }
    std::fs::write(playground_dir.join(index), PLAYGROUND_PAGE)?;
    println!("wrote {}", playground_dir.display());
    let wickwood_dir = root.join("dist/web/wickwood");
    std::fs::create_dir_all(&wickwood_dir)?;
    for file in [js, wasm] {
        std::fs::copy(out_dir.join(file), wickwood_dir.join(file))?;
    }
    std::fs::write(wickwood_dir.join(index), WICKWOOD_PAGE)?;
    std::fs::write(wickwood_dir.join("embed.html"), WICKWOOD_EMBED)?;
    std::fs::write(wickwood_dir.join("play.js"), WICKWOOD_SCRIPT)?;
    println!("wrote {}", wickwood_dir.display());
    let juice_dir = root.join("dist/web/juice");
    std::fs::create_dir_all(&juice_dir)?;
    for file in [js, wasm] {
        std::fs::copy(out_dir.join(file), juice_dir.join(file))?;
    }
    std::fs::write(juice_dir.join(index), JUICE_PAGE)?;
    println!("wrote {}", juice_dir.display());
    let knockabout_dir = root.join("dist/web/knockabout");
    std::fs::create_dir_all(&knockabout_dir)?;
    for file in [js, wasm] {
        std::fs::copy(out_dir.join(file), knockabout_dir.join(file))?;
    }
    std::fs::write(knockabout_dir.join(index), KNOCKABOUT_PAGE)?;
    println!("wrote {}", knockabout_dir.display());
    let wasm = out_dir.join(wasm);
    let raw = std::fs::metadata(&wasm)?.len();
    let gzip = compressed_size("gzip", &["-9", "-c"], &wasm);
    let brotli = compressed_size("brotli", &["-q", "11", "-c"], &wasm);
    println!(
        "wrote {} (wasm {raw} bytes, gzip {}, brotli {})",
        out_dir.display(),
        gzip.map_or("n/a".into(), |n| n.to_string()),
        brotli.map_or("n/a".into(), |n| n.to_string())
    );
    Ok(())
}
