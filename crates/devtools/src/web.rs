//! Browser builds: compiles a package's library to a wasm module, runs the wasm-bindgen tool that matches
//! `Cargo.lock` on it, and writes the module and the game's pages into one folder. The engine's `cargo xtask web` and a
//! game repository's `xtask` both build through [`build`].

use anyhow::{Context, bail};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The wasm target every browser build compiles for.
pub const TARGET: &str = "wasm32-unknown-unknown";
/// The name of the generated module files: `linterna_web.js` and `linterna_web_bg.wasm`.
const OUT_NAME: &str = "linterna_web";
/// The files every built folder holds: the page, the JavaScript glue and the wasm module.
pub const OUTPUT_FILES: [&str; 3] = ["index.html", "linterna_web.js", "linterna_web_bg.wasm"];

/// What a page says over a game whose shop is the pretend store. A module holds these words only when it was built with
/// the `web` crate's `test-store` feature, which is how [`refuse_pretend_store`] knows one.
pub const PRETEND_STORE_BANNER: &str = "Pretend store: nothing here costs money";

/// Refuses the built folder `dir` when its module has the pretend store. Every command that packs a build for players
/// calls it: there, anyone could take what the game sells for nothing.
pub fn refuse_pretend_store(dir: &Path) -> anyhow::Result<()> {
    let wasm = dir.join(OUTPUT_FILES[2]);
    let module = std::fs::read(&wasm).with_context(|| format!("reading {}", wasm.display()))?;
    let banner = PRETEND_STORE_BANNER.as_bytes();
    if module.windows(banner.len()).any(|w| w == banner) {
        bail!(
            "{} was built with --test-store, so its shop gives everything away; build it again without",
            wasm.display()
        );
    }
    Ok(())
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

/// What [`build`] makes: `package`'s library as a wasm module, with its default features (`features: None`) or only
/// the listed ones, and the `pages` (file name and text) written next to it in `out`.
#[derive(Debug, Clone, Copy)]
pub struct WebBuild<'a> {
    pub package: &'a str,
    pub features: Option<&'a [&'a str]>,
    pub pages: &'a [(&'a str, &'a str)],
    pub out: &'a Path,
}

/// The `cargo` arguments that build `package`'s wasm module: with its default features, or with only `features`.
pub fn cargo_args(package: &str, features: Option<&[&str]>) -> Vec<String> {
    let mut args: Vec<String> = [
        "rustc",
        "-p",
        package,
        "--lib",
        "--release",
        "--target",
        TARGET,
        "--crate-type",
        "cdylib",
    ]
    .map(String::from)
    .into();
    if let Some(features) = features {
        let features = features.join(",");
        args.extend([
            "--no-default-features".into(),
            "--features".into(),
            features,
        ]);
    }
    args
}

/// Builds the wasm module and runs wasm-bindgen on it into `out_dir`.
fn module(root: &Path, build: &WebBuild, out_dir: &Path) -> anyhow::Result<()> {
    let args = cargo_args(build.package, build.features);
    ensure_bindgen(root)?;
    // Size-oriented release settings for this build only; the workspace manifest is not touched.
    let mut cargo = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    cargo
        .current_dir(root)
        // `cargo rustc --crate-type cdylib` makes the wasm module without a `[lib]` section in the crate's manifest.
        .args(&args)
        .env("CARGO_PROFILE_RELEASE_OPT_LEVEL", "s")
        .env("CARGO_PROFILE_RELEASE_LTO", "true")
        .env("CARGO_PROFILE_RELEASE_CODEGEN_UNITS", "1")
        .env("CARGO_PROFILE_RELEASE_STRIP", "debuginfo");
    // Cargo reports where it wrote the module, so the build follows `CARGO_TARGET_DIR` and `build.target-dir` instead of
    // assuming `<root>/target`. Diagnostics still go to the terminal; only the JSON messages are read.
    cargo
        .arg("--message-format=json-render-diagnostics")
        .stdout(Stdio::piped());
    let what = format!(
        "`cargo {}` (is the target installed? `rustup target add {TARGET}`)",
        args.join(" ")
    );
    let output = cargo
        .output()
        .with_context(|| format!("could not start {what}"))?;
    if !output.status.success() {
        bail!("{what} failed");
    }
    let wasm = wasm_artifact(&String::from_utf8_lossy(&output.stdout))
        .with_context(|| format!("{what} reported no wasm module"))?;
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
        .arg(wasm);
    run(&mut bindgen, "wasm-bindgen")
}

/// The wasm module in the JSON messages of a `cargo rustc --crate-type cdylib --message-format=json...` build: the one
/// `.wasm` file a cdylib artifact lists, wherever the target directory is. `None` when there is not exactly one.
pub fn wasm_artifact(messages: &str) -> Option<PathBuf> {
    let mut found = messages
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|m| m["reason"] == "compiler-artifact")
        .filter(|m| {
            m["target"]["kind"]
                .as_array()
                .is_some_and(|kinds| kinds.iter().any(|k| k == "cdylib"))
        })
        .flat_map(|m| {
            m["filenames"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
        })
        .filter_map(|f| f.as_str().map(PathBuf::from))
        .filter(|f| f.extension().is_some_and(|e| e == "wasm"));
    let wasm = found.next()?;
    found.next().is_none().then_some(wasm)
}

/// Writes the pages into `dir`.
pub fn write_pages(pages: &[(&str, &str)], dir: &Path) -> anyhow::Result<()> {
    for (name, text) in pages {
        std::fs::write(dir.join(name), text)?;
    }
    Ok(())
}

/// Prints the module's size in `dir`, raw and compressed.
pub fn report(dir: &Path) -> anyhow::Result<()> {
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

/// Copies the clips of the game behind the web package `package` into `out/videos/`, where its page fetches them:
/// the package's own, or, for a `<game>_web` crate, the game's.
pub fn copy_web_videos(root: &Path, package: &str, out: &Path) -> anyhow::Result<()> {
    for game in [Some(package), package.strip_suffix("_web")]
        .into_iter()
        .flatten()
    {
        crate::assets::copy_videos(root, game, &out.join("videos"))?;
    }
    Ok(())
}

/// Builds the module, writes the pages and the game's clips into `build.out`, then prints the module's size.
pub fn build(root: &Path, build: &WebBuild) -> anyhow::Result<()> {
    module(root, build, build.out)?;
    write_pages(build.pages, build.out)?;
    copy_web_videos(root, build.package, build.out)?;
    report(build.out)
}
