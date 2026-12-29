use crate::gate::assertions::{code_with_strings, is_word, skip_token};
use crate::gate::git::worktree;
use crate::gate::report::{Report, Status};
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::process::Command;

const APPROVED: &str = "wgpu winit pollster bytemuck rayon serde serde_json schemars png clap thiserror anyhow tracing tracing-subscriber wasm-bindgen wasm-bindgen-futures web-sys web-time rmcp tokio gilrs cpal hound lewton fontdue naga vorbis-enc miniz_oxide gif jiff ureq tungstenite rustls getrandom sha2 wasmi wasmparser accesskit accesskit_winit oxideav-theora oxideav-core ogg js-sys once_cell";
/// Crates allowed only as dev-dependencies: test tools that must never reach a shipped build.
const DEV_ONLY: &str = "proptest wat";
/// Native bridge crates allowed `unsafe` code (guarded by `#![deny(unsafe_op_in_unsafe_fn)]`), matched strictly
/// by package name and directory, along with the platform binding crates only that crate may depend on.
struct NativeCrate {
    name: &'static str,
    dir: &'static str,
    approved_deps: &'static str,
}

const NATIVE_CRATES: &[NativeCrate] = &[
    NativeCrate {
        name: "ios_native",
        dir: "crates/ios_native",
        approved_deps: "objc2 block2 objc2-foundation objc2-game-controller objc2-avf-audio",
    },
    NativeCrate {
        name: "android_native",
        dir: "crates/android_native",
        approved_deps: "jni",
    },
    NativeCrate {
        name: "apple_services",
        dir: "crates/apple_services",
        approved_deps: "objc2 block2 objc2-foundation",
    },
];

/// Returns the matching native crate entry if both package name and folder match.
fn native_crate(name: &str, manifest: &Path, root: &Path) -> Option<&'static NativeCrate> {
    NATIVE_CRATES
        .iter()
        .find(|c| name == c.name && manifest.parent() == Some(root.join(c.dir).as_path()))
}

/// Whether `dir` (a `crates/*/src` or `xtask/src` path) is one of the native crate source folders.
fn is_native_src_dir(dir: &Path, repo: &Path) -> bool {
    NATIVE_CRATES
        .iter()
        .any(|c| dir == repo.join(c.dir).join("src"))
}
const INSTALL: &str = "cargo install cargo-deny --locked";

/// The source with comments and string, raw string and character literals blanked (newlines kept).
fn code_only(src: &str) -> String {
    let b = src.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        if let Some(next) = skip_token(b, i) {
            out.extend(
                b[i..next]
                    .iter()
                    .map(|&c| if c == b'\n' { c } else { b' ' }),
            );
            i = next;
        } else if is_word(b[i]) {
            let start = i;
            while i < b.len() && is_word(b[i]) {
                i += 1;
            }
            out.extend(&b[start..i]);
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn line_has_float(line: &str) -> bool {
    let b = line.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if !is_word(b[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < b.len() && is_word(b[i]) {
            i += 1;
        }
        let word = &line[start..i];
        if word == "f32" || word == "f64" {
            return true;
        }
        if !word.as_bytes()[0].is_ascii_digit() {
            continue;
        }
        let radix = ["0x", "0b", "0o"].iter().any(|p| word.starts_with(p));
        if !radix && (word.ends_with("f32") || word.ends_with("f64")) {
            return true;
        }
        // `t.0.1` indexes a tuple; `1..2.5` is a range followed by a float.
        let tuple_index =
            start >= 1 && b[start - 1] == b'.' && !(start >= 2 && b[start - 2] == b'.');
        let next = b.get(i + 1).copied();
        let decimal = word.bytes().all(|c| c.is_ascii_digit() || c == b'_');
        if decimal && !tuple_index && b.get(i) == Some(&b'.') {
            let fraction = next.is_some_and(|c| c.is_ascii_digit());
            let bare = next.is_none_or(|c| c != b'.' && c != b'_' && !c.is_ascii_alphabetic());
            if fraction || bare {
                return true;
            }
        }
        let w = word.as_bytes();
        if !radix {
            for j in 1..w.len() {
                let exponent = matches!(w[j], b'e' | b'E') && w[j - 1].is_ascii_digit();
                let signed = j + 1 == w.len() && matches!(b.get(i), Some(b'+' | b'-'));
                if exponent && (signed || w.get(j + 1).is_some_and(u8::is_ascii_digit)) {
                    return true;
                }
            }
        }
    }
    false
}

/// 1-based lines with `f32`, `f64`, a float literal or a float suffix, outside comments and string literals.
pub fn float_violations(src: &str) -> Vec<usize> {
    let code = code_only(src);
    let lines = code.lines().enumerate();
    lines
        .filter(|(_, l)| line_has_float(l))
        .map(|(i, _)| i + 1)
        .collect()
}

fn line_has_hash_map(line: &str) -> bool {
    let b = line.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if !is_word(b[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < b.len() && is_word(b[i]) {
            i += 1;
        }
        let word = &line[start..i];
        if word == "HashMap" || word == "HashSet" {
            return true;
        }
        if matches!(word, "hash_map" | "hash_set") {
            let after_mod = line[i..].trim_start().starts_with("::");
            let before = line[..start].trim_end();
            let under_collections = before
                .strip_suffix("::")
                .is_some_and(|p| p.trim_end().ends_with("collections"));
            if after_mod || under_collections {
                return true;
            }
        }
    }
    false
}

/// 1-based lines with `HashMap`, `HashSet`, or `std::collections::{hash_map, hash_set}` outside comments and literals.
pub fn hash_map_violations(src: &str) -> Vec<usize> {
    let code = code_only(src);
    code.lines()
        .enumerate()
        .filter(|(_, l)| line_has_hash_map(l))
        .map(|(i, _)| i + 1)
        .collect()
}

fn walk(dir: &Path, krate: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let (path, kind) = (entry.path(), entry.file_type());
        let name = entry.file_name();
        if kind.as_ref().is_ok_and(|k| k.is_dir()) {
            let top = dir == krate && (name == "tests" || name == "target");
            if !top {
                walk(&path, krate, out);
            }
        } else if let Some(ext) = path.extension().and_then(|e| e.to_str())
            && ["rs", "wgsl"].contains(&ext.to_ascii_lowercase().as_str())
        {
            out.push(path);
        }
    }
}

/// Every `.rs` and `.wgsl` file under each crate root (`crates/*`, `xtask`) except its `tests/` and `target/`.
/// Symlinks are not followed (the protected check rejects them).
pub fn source_files(root: &Path) -> Vec<PathBuf> {
    let crates = std::fs::read_dir(root.join("crates")).into_iter().flatten();
    let mut roots: Vec<PathBuf> = crates.flatten().map(|e| e.path()).collect();
    roots.push(root.join("xtask"));
    let mut files = Vec::new();
    roots.iter().for_each(|r| walk(r, r, &mut files));
    files
}

fn is_rust(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("rs"))
}

/// `#[path = ..]`, `cfg_attr(.., path = ..)` and `include!` pull in code from outside what the scans read.
pub fn forbidden_constructs(src: &str) -> Vec<&'static str> {
    let squeezed: String = code_only(src).split_whitespace().collect();
    let mut found = Vec::new();
    for attr in squeezed.split("#[").skip(1) {
        let attr = attr.split(']').next().unwrap_or("");
        if attr.starts_with("path=") || (attr.starts_with("cfg_attr(") && attr.contains("path=")) {
            found.push("a #[path] attribute");
        }
    }
    if ["include!(", "include![", "include!{"]
        .iter()
        .any(|p| squeezed.contains(p))
    {
        found.push("include!");
    }
    found
}

/// Held-out matches carry no file or line (that would be an oracle): one line for all of them.
pub fn redact_held_out(found: Vec<String>) -> Vec<String> {
    const HELD: &str = "source matches a held-out scenario identity";
    let mut out: Vec<String> = found
        .iter()
        .filter(|f| !f.ends_with(HELD))
        .cloned()
        .collect();
    if out.len() < found.len() {
        out.push(HELD.into());
    }
    out
}

/// `src` directories: `crates/*/src` and `xtask/src`, as absolute paths under `root`.
fn source_dirs(root: &Path) -> Vec<PathBuf> {
    let crates = std::fs::read_dir(root.join("crates")).into_iter().flatten();
    let mut dirs: Vec<PathBuf> = crates.flatten().map(|e| e.path().join("src")).collect();
    dirs.push(root.join("xtask/src"));
    dirs
}

fn relative(root: &Path, p: &Path) -> PathBuf {
    p.strip_prefix(root).unwrap_or(p).to_path_buf()
}

/// Crate roots lacking `#![forbid(unsafe_code)]`, relative to `repo`.
pub fn missing_forbid_unsafe(repo: &Path) -> Vec<PathBuf> {
    let mut missing = Vec::new();
    for dir in source_dirs(repo) {
        for name in ["lib.rs", "main.rs"] {
            let path = dir.join(name);
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let squeezed: String = code_only(&text).split_whitespace().collect();
            // Native bridge crates may use `unsafe`, but only with unsafe operations confined to `unsafe` blocks.
            let native = is_native_src_dir(&dir, repo)
                && name == "lib.rs"
                && squeezed.contains("#![deny(unsafe_op_in_unsafe_fn)]");
            if !native && !squeezed.contains("#![forbid(unsafe_code)]") {
                missing.push(relative(repo, &path));
            }
        }
    }
    missing
}

/// Source files under each crate root (not `tests/`) that contain `#[cfg(test)]`, relative to `repo`.
pub fn cfg_test_files(repo: &Path) -> Vec<PathBuf> {
    let mut files = source_files(repo);
    files.retain(|f| {
        let text = std::fs::read_to_string(f).unwrap_or_default();
        let squeezed: String = code_only(&text).split_whitespace().collect();
        is_rust(f) && (squeezed.contains("#[cfg(test)]") || squeezed.contains("#![cfg(test)]"))
    });
    files.iter().map(|f| relative(repo, f)).collect()
}

pub(crate) fn metadata(root: &Path) -> Result<serde_json::Value> {
    let mut cmd = Command::new("cargo");
    crate::gate::env::scrub(&mut cmd);
    let out = cmd
        .current_dir(root)
        .args([
            "metadata",
            "--format-version",
            "1",
            "--no-deps",
            "--offline",
        ])
        .output()
        .context("failed to run cargo metadata")?;
    if !out.status.success() {
        bail!(
            "cargo metadata: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(serde_json::from_slice(&out.stdout)?)
}

/// Direct dependencies of every workspace member that are neither approved nor workspace crates; any git
/// dependency, and any path dependency outside the workspace.
pub fn unapproved_dependencies(root: &Path) -> Result<Vec<String>> {
    let meta = metadata(root)?;
    let root_dir = PathBuf::from(meta["workspace_root"].as_str().unwrap_or_default());
    let packages = meta["packages"]
        .as_array()
        .context("no packages in metadata")?;
    let dirs: Vec<PathBuf> = packages
        .iter()
        .filter_map(|p| {
            Some(
                Path::new(p["manifest_path"].as_str()?)
                    .parent()?
                    .to_path_buf(),
            )
        })
        .collect();
    let mut bad = Vec::new();
    for package in packages {
        let deps = package["dependencies"]
            .as_array()
            .context("no dependencies array")?;
        for dep in deps {
            let (name, kind) = (dep["name"].as_str().unwrap_or("?"), dep["kind"].as_str());
            let user = package["name"].as_str().unwrap_or("?");
            let manifest = Path::new(package["manifest_path"].as_str().unwrap_or(""));
            let native = native_crate(user, manifest, &root_dir);
            let member = dep["path"]
                .as_str()
                .is_some_and(|p| dirs.iter().any(|d| d == Path::new(p)));
            let allowed = member
                || APPROVED.split(' ').any(|a| a == name)
                || native.is_some_and(|c| c.approved_deps.split(' ').any(|a| a == name))
                || (kind == Some("dev") && DEV_ONLY.split(' ').any(|d| d == name));
            let git = dep["source"]
                .as_str()
                .is_some_and(|s| s.starts_with("git+"));
            let outside = dep["path"]
                .as_str()
                .is_some_and(|p| !dirs.iter().any(|d| d == Path::new(p)));
            if !allowed || git || outside {
                let why = if git {
                    "git source"
                } else if outside {
                    "path outside the workspace"
                } else {
                    "not approved"
                };
                bad.push(format!(
                    "{user} depends on `{name}` ({}): {why}",
                    kind.unwrap_or("normal")
                ));
            }
        }
    }
    Ok(bad)
}

/// Workspace members without `[lints] workspace = true`, and a missing `unsafe_code = "forbid"` workspace lint.
pub fn missing_workspace_lints(root: &Path) -> Result<Vec<String>> {
    let meta = metadata(root)?;
    let root_dir = PathBuf::from(meta["workspace_root"].as_str().unwrap_or_default());
    let mut bad = Vec::new();
    // Whitespace-free text with TOML comments (an unquoted `#` to end of line) removed.
    let squeeze = |t: &str| -> String {
        let lines = t.lines().map(|l| {
            let mut quoted = false;
            let end = l.find(|c| {
                quoted ^= c == '"';
                c == '#' && !quoted
            });
            &l[..end.unwrap_or(l.len())]
        });
        lines.flat_map(|l| l.split_whitespace()).collect()
    };
    let rootless = squeeze(&std::fs::read_to_string(root.join("Cargo.toml")).unwrap_or_default());
    if !rootless.contains("[workspace.lints.rust]") || !rootless.contains("unsafe_code=\"forbid\"")
    {
        bad.push("Cargo.toml: missing [workspace.lints.rust] unsafe_code = \"forbid\"".to_string());
    }
    for package in meta["packages"]
        .as_array()
        .context("no packages in metadata")?
    {
        let path = package["manifest_path"].as_str().unwrap_or("");
        // The workspace lints forbid unsafe code, which the native bridge crates need.
        if native_crate(
            package["name"].as_str().unwrap_or(""),
            Path::new(path),
            &root_dir,
        )
        .is_some()
        {
            continue;
        }
        let text = squeeze(&std::fs::read_to_string(path).unwrap_or_default());
        let section = text
            .split("[lints]")
            .nth(1)
            .and_then(|t| t.split('[').next());
        if section.is_none_or(|s| !s.contains("workspace=true")) {
            bad.push(format!(
                "{}: missing `[lints] workspace = true`",
                package["name"].as_str().unwrap_or("?")
            ));
        }
    }
    Ok(bad)
}

/// Runs a command in `dir`; the error is the tail of its output. `target` overrides `CARGO_TARGET_DIR`, which the
/// cached parallel stage uses to give each job its own seeded target.
fn run(dir: &Path, program: &str, args: &[&str], target: Option<&Path>) -> Result<(), String> {
    let mut cmd = Command::new(program);
    crate::gate::env::scrub(&mut cmd);
    if let Some(target) = target {
        cmd.env("CARGO_TARGET_DIR", target);
    }
    let started = std::time::Instant::now();
    let out = cmd.current_dir(dir).args(args).output();
    let label = crate::gate::report::command_label(program, args, dir);
    println!(
        "{}",
        crate::gate::report::timed_line(&label, started.elapsed().as_secs_f64())
    );
    let out = out.map_err(|e| format!("{program}: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let tail: Vec<&str> = text.lines().rev().take(25).collect();
    let tail: Vec<&str> = tail.into_iter().rev().collect();
    Err(format!(
        "`{program} {}` failed:\n{}",
        args.join(" "),
        tail.join("\n")
    ))
}

/// For each workspace member with a non-empty `default` feature list, `cargo check -p <name> --no-default-features`
/// on its library and binaries (tests run under defaults): one message per crate that fails, with the tail of the error. Unreadable metadata is one failure.
pub fn minimal_feature_failures(root: &Path) -> Vec<String> {
    minimal_feature_failures_with_target(root, None)
}

pub fn minimal_feature_failures_with_target(root: &Path, target: Option<&Path>) -> Vec<String> {
    let meta = match metadata(root) {
        Ok(m) => m,
        Err(e) => return vec![format!("{e:#}")],
    };
    let packages = meta["packages"].as_array().cloned().unwrap_or_default();
    let mut found = Vec::new();
    for package in packages {
        let defaults = package["features"]["default"].as_array();
        let Some(name) = package["name"].as_str() else {
            continue;
        };
        if defaults.is_some_and(|d| !d.is_empty()) {
            // Shipped code only: `--lib` errors on a package without a library, so each flag needs its target kind.
            let kinds: Vec<&str> = package["targets"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|t| t["kind"].as_array().into_iter().flatten())
                .filter_map(|k| k.as_str())
                .collect();
            const LIBS: [&str; 6] = ["lib", "rlib", "dylib", "cdylib", "staticlib", "proc-macro"];
            let mut args = vec!["check", "-p", name, "--no-default-features"];
            if kinds.iter().any(|k| LIBS.contains(k)) {
                args.push("--lib");
            }
            if kinds.contains(&"bin") {
                args.push("--bins");
            }
            if let Err(e) = run(root, "cargo", &args, target) {
                found.push(format!(
                    "{name} does not build with its default features off: {e}"
                ));
            }
        }
    }
    found
}

/// Crates scanned whole for floats: the numbers, the simulation, every crate holding simulation geometry
/// (fixed rule 1 of the shapes and maps contract), the pure rollback netcode core (rollback netcode
/// decision 11), skeletal animation (skeletal animation contract, rule 7), design by goals' statistics and
/// search (design-by-goals decision 9), runtime content packs and the mod host (mods and runtime content contract,
/// rules 21 and 23), the 3D simulation crates (`scene3d`, `assets3d`, `geom3d`, `physics3d`, `skel3d`, `nav3d`,
/// `field3d`), and the one-bit renderer and handheld runner, whose processors have no fast double precision.
const FLOAT_FREE_CRATES: [&str; 20] = [
    "fixed",
    "sim",
    "geom",
    "physics",
    "nav",
    "world",
    "netplay",
    "skel",
    "goals",
    "content",
    "mods",
    "scene3d",
    "assets3d",
    "geom3d",
    "physics3d",
    "skel3d",
    "nav3d",
    "render_mono",
    "handheld",
    "field3d",
];

fn deterministic_rust_files(root: &Path) -> Vec<PathBuf> {
    let mut files = source_files(root);
    files.retain(|f| {
        let rel = relative(root, f);
        is_rust(f)
            && FLOAT_FREE_CRATES
                .iter()
                .any(|k| rel.starts_with(Path::new("crates").join(k)))
    });
    files
}

pub fn float_failures(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for file in deterministic_rust_files(root) {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        for line in float_violations(&text) {
            found.push(format!(
                "{}:{line}: float in simulation code",
                relative(root, &file).display()
            ));
        }
    }
    found
}

pub fn hash_map_failures(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for file in deterministic_rust_files(root) {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        for line in hash_map_violations(&text) {
            found.push(format!(
                "{}:{line}: HashMap or HashSet in simulation code (use Vec or BTreeMap)",
                relative(root, &file).display()
            ));
        }
    }
    found
}

/// `(name, seed, held_out)` of every scenario file in `dirs` (files that do not parse are skipped; the
/// determinism check reports those). The flag marks a held-out directory.
fn scenario_identities(dirs: &[(PathBuf, bool)]) -> Vec<(String, u64, bool)> {
    let mut found = Vec::new();
    for (dir, held) in dirs {
        for file in super::determinism::json_files(dir).unwrap_or_default() {
            let text = std::fs::read_to_string(&file).unwrap_or_default();
            let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
            if let (Some(name), Some(seed)) = (v["name"].as_str(), v["seed"].as_u64()) {
                found.push((name.to_string(), seed, *held));
            }
        }
    }
    found
}

/// A lowercase token with `_` separators, a type suffix and a `0x` prefix removed.
fn number_token(word: &str) -> String {
    let w = word.to_lowercase().replace('_', "");
    let w = ["u32", "u64", "i32", "i64", "usize"]
        .iter()
        .find_map(|suffix| w.strip_suffix(suffix))
        .unwrap_or(&w);
    w.strip_prefix("0x").unwrap_or(w).to_string()
}

/// Source lines (`crates/*/src`, `xtask/src`) that mention a scenario name, or a scenario seed as a decimal or
/// lowercase hex number (any case, with or without `0x`, `_` separators and a type suffix). `dirs` pairs a
/// directory with whether it is held out; a held-out match reports only the file and line, never the value.
pub fn scenario_violations(root: &Path, dirs: &[(PathBuf, bool)]) -> Vec<String> {
    let identities = scenario_identities(dirs);
    let mut found = Vec::new();
    for file in source_files(root) {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        for (n, line) in text.lines().enumerate() {
            let words: Vec<String> = line
                .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .map(number_token)
                .collect();
            for (name, seed, held) in &identities {
                let (dec, hex) = (seed.to_string(), format!("{seed:x}"));
                let named = line.contains(name.as_str());
                if !(named || words.iter().any(|w| *w == dec || *w == hex)) {
                    continue;
                }
                let at = format!("{}:{}", relative(root, &file).display(), n + 1);
                found.push(match (held, named) {
                    (true, _) => format!("{at}: source matches a held-out scenario identity"),
                    (_, true) => format!("{at}: contains scenario name {name:?}"),
                    _ => format!("{at}: contains scenario seed {seed}"),
                });
            }
        }
    }
    found
}

/// `scenario_violations` for directories that are all tuning scenarios (nothing held out).
pub fn scenario_name_violations(root: &Path, dirs: &[PathBuf]) -> Vec<String> {
    let dirs: Vec<(PathBuf, bool)> = dirs.iter().map(|d| (d.clone(), false)).collect();
    scenario_violations(root, &dirs)
}

/// The crates the determinism check compiles.
const DETERMINISM_CRATES: [&str; 4] = ["crates/fixed", "crates/sim", "crates/replay", "xtask"];

/// For a source file of a determinism crate (`file` relative to the repository root), every `include_str` or
/// `include_bytes` word outside comments and literals that is not `!("<plain literal path>")` resolving inside that
/// crate's own directory. A file the lexer cannot read is one violation (fails closed).
pub fn include_escapes(file: &str, text: &str) -> Vec<String> {
    let Some(krate) = DETERMINISM_CRATES
        .iter()
        .find(|c| file.starts_with(&format!("{c}/")))
    else {
        return Vec::new();
    };
    let Ok(kept) = code_with_strings(text) else {
        return vec![format!(
            "{file}: cannot be read to check include_str!/include_bytes!"
        )];
    };
    let (b, mut i, mut found) = (kept.as_bytes(), 0, Vec::new());
    while i < b.len() {
        if let Some(next) = skip_token(b, i) {
            i = next;
            continue;
        }
        let end = i + b[i..].iter().take_while(|&&c| is_word(c)).count();
        let word = &kept[i..end.max(i)];
        if matches!(word, "include_str" | "include_bytes") && !inside_call(file, krate, &kept, end)
        {
            found.push(format!("{file}: `{word}` in a determinism crate must be `{word}!(\"<path>\")` with a literal path inside {krate}/"));
        }
        i = end.max(i + 1);
    }
    found
}

/// True when `kept[at..]` is `!("<path>")` (whitespace allowed) with a plain relative path that, resolved from the
/// directory of `file`, stays inside `krate`.
fn inside_call(file: &str, krate: &str, kept: &str, at: usize) -> bool {
    let b = kept.as_bytes();
    let ws = |k: usize| {
        k + b[k.min(b.len())..]
            .iter()
            .take_while(|c| c.is_ascii_whitespace())
            .count()
    };
    let (bang, open) = (ws(at), ws(ws(at) + 1));
    let quote = ws(open + 1);
    if b.get(bang) != Some(&b'!') || b.get(open) != Some(&b'(') || b.get(quote) != Some(&b'"') {
        return false;
    }
    let Some(close) = skip_token(b, quote) else {
        return false;
    };
    let arg = &kept[quote + 1..(close - 1).max(quote + 1)];
    let plain = arg
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || b"_./-".contains(&c));
    let mut dir: Vec<&str> = file.split('/').collect();
    dir.pop();
    for part in arg.split('/') {
        match part {
            ".." if dir.pop().is_none() => return false,
            ".." | "." | "" => {}
            p => dir.push(p),
        }
    }
    let base: Vec<&str> = krate.split('/').collect();
    let inside = dir.len() > base.len() && dir.starts_with(&base);
    b.get(ws(close)) == Some(&b')') && plain && inside && !arg.is_empty() && !arg.starts_with('/')
}

fn failures(root: &Path, target: Option<&Path>) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let (fmt, clippy) = (
        run(root, "cargo", &["fmt", "--all", "--check"], target),
        run(
            root,
            "cargo",
            &[
                "clippy",
                "--workspace",
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ],
            target,
        ),
    );
    found.extend([fmt, clippy].into_iter().filter_map(Result::err));
    found.extend(float_failures(root));
    found.extend(hash_map_failures(root));
    found.extend(minimal_feature_failures_with_target(root, target));
    for p in missing_forbid_unsafe(root) {
        found.push(format!("{}: missing #![forbid(unsafe_code)]", p.display()));
    }
    let dirs = [
        (root.join("scenarios"), false),
        (super::determinism::held_out_dir(), true),
    ];
    found.extend(redact_held_out(scenario_violations(root, &dirs)));
    for file in source_files(root).iter().filter(|f| is_rust(f)) {
        let text = std::fs::read_to_string(file).unwrap_or_default();
        found.extend(include_escapes(
            &relative(root, file).to_string_lossy(),
            &text,
        ));
        for what in forbidden_constructs(&text) {
            found.push(format!(
                "{}: {what} in source",
                relative(root, file).display()
            ));
        }
    }
    for p in cfg_test_files(root) {
        found.push(format!(
            "{}: #[cfg(test)] in source (tests live in tests/)",
            p.display()
        ));
    }
    for result in [unapproved_dependencies(root), missing_workspace_lints(root)] {
        match result {
            Ok(bad) => found.extend(bad),
            Err(e) => found.push(format!("{e:#}")),
        }
    }
    if run(root, "cargo", &["deny", "--version"], target).is_err() {
        found.push(format!("cargo-deny is not installed; run `{INSTALL}`"));
    } else if let Err(e) = run(root, "cargo", &["deny", "check"], target) {
        found.push(e);
    }
    found
}

pub fn check(report: &mut Report, repo: &Path, candidate: &str) {
    check_with_target(report, repo, candidate, None)
}

pub fn check_with_target(report: &mut Report, repo: &Path, candidate: &str, target: Option<&Path>) {
    let result = worktree(repo, candidate).map(|root| failures(&root, target));
    match result {
        Ok(f) if f.is_empty() => report.add(
            "static",
            Status::Pass,
            "fmt, clippy, minimal features, no floats, no HashMap/HashSet, forbid(unsafe_code), no cfg(test), approved dependencies, cargo deny",
        ),
        Ok(f) => report.add("static", Status::Fail, &f.join("\n")),
        Err(e) => report.add("static", Status::Fail, &format!("{e:#}")),
    }
}
