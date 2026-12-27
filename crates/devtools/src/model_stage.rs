//! Models cooked for one platform, and how a release build is told to use them in place of the packed ones.
//!
//! The generated `models.rs` of every crate reads `$LINTERNA_MODEL_STAGE/<crate>/<model>.l3d` under
//! `cfg(linterna_model_stage)`. That flag reaches every crate of a build, so a stage holds the models of every crate the
//! game uses. It is set by a cargo config file in the stage, passed with `--config`: cargo adds that to the flags a
//! game already has, where `RUSTFLAGS` and the like would replace them.

use crate::models3d_pack::{
    L3d2Profile, MODEL_STAGE_ENV, MODEL_STAGE_RUSTFLAGS, model_stage_root, model_stage_rustflags,
    stage_models_for_profile,
};
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The cargo config file in a stage.
pub const MODEL_STAGE_CONFIG: &str = "cargo.toml";

/// Reads an environment variable.
pub type Env<'a> = &'a dyn Fn(&str) -> Option<String>;

/// This process's environment.
pub fn process_env(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// The release build to stage models for.
pub struct ModelStage<'a> {
    /// The workspace, and the folder that cargo runs in.
    pub root: &'a Path,
    pub package: &'a str,
    /// The package's own folder.
    pub dir: &'a Path,
    pub profile: L3d2Profile,
    /// The target triples that will be built.
    pub targets: &'a [&'a str],
    /// The environment that cargo will run in.
    pub env: Env<'a>,
}

impl ModelStage<'_> {
    /// Cooks the models of the game and of every crate it uses, and returns the stage's folder. `None` when the game
    /// has no models: it is then built as always.
    pub fn write(&self) -> Result<Option<PathBuf>> {
        let stage = std::path::absolute(model_stage_root(self.root, self.package, self.profile))?;
        let own = stage.join(self.package);
        if stage_models_for_profile(self.dir, &own, self.profile)?.is_none() {
            return Ok(None);
        }
        for (name, dir) in self.used_crates()? {
            stage_used_crate(&dir, &stage.join(&name), self.profile)
                .with_context(|| format!("the models of {name}, which {} uses", self.package))?;
        }
        let config = stage.join(MODEL_STAGE_CONFIG);
        std::fs::write(&config, self.config()?)
            .with_context(|| format!("write {}", config.display()))?;
        Ok(Some(stage))
    }

    /// The name and folder of every crate linked into the game, without the game.
    fn used_crates(&self) -> Result<Vec<(String, PathBuf)>> {
        let mut cmd = Command::new(cargo());
        cmd.current_dir(self.root)
            .args(["metadata", "--format-version", "1"]);
        if self.root.join("Cargo.lock").is_file() {
            cmd.arg("--locked");
        }
        for target in self.targets {
            cmd.args(["--filter-platform", target]);
        }
        let metadata: Value = serde_json::from_slice(&output(&mut cmd)?)?;
        let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
        let packages = list(&metadata["packages"]);
        let nodes = list(&metadata["resolve"]["nodes"]);
        let members = list(&metadata["workspace_members"]);
        let game = packages
            .iter()
            .find(|p| p["name"] == self.package && members.contains(&p["id"]))
            .with_context(|| format!("no package {} in the workspace", self.package))?;
        let (mut seen, mut next) = (BTreeSet::new(), vec![game["id"].clone()]);
        while let Some(id) = next.pop() {
            if !seen.insert(id.as_str().unwrap_or_default().to_owned()) {
                continue;
            }
            let node = nodes.iter().find(|n| n["id"] == id);
            for dep in node.map(|n| list(&n["deps"])).unwrap_or_default() {
                // A kind of null is an ordinary dependency; the others are for tests and build scripts.
                if list(&dep["dep_kinds"]).iter().any(|k| k["kind"].is_null()) {
                    next.push(dep["pkg"].clone());
                }
            }
        }
        let used = packages.iter().filter(|p| {
            p["id"] != game["id"] && p["id"].as_str().is_some_and(|i| seen.contains(i))
        });
        used.map(|p| {
            let field = |k: &str| p[k].as_str().with_context(|| format!("cargo gave no {k}"));
            let manifest = Path::new(field("manifest_path")?);
            let dir = manifest.parent().context("a manifest has a folder")?;
            Ok((field("name")?.to_owned(), dir.to_path_buf()))
        })
        .collect()
    }

    fn config(&self) -> Result<String> {
        // Cargo joins the flags of every table that matches the target. This one always does, and no game's own config
        // has a table with the same name.
        let flags: Vec<&str> = MODEL_STAGE_RUSTFLAGS.split(' ').collect();
        let mut text = format!(
            "# Written by the release builder.\n[target.'cfg(any(all(), linterna_model_stage))']\nrustflags = {flags:?}\n"
        );
        // Flags for a target replace those for every build, so where the game has only the latter, repeat them.
        let general = self.general_flags()?;
        let Some((general, config)) = general.filter(|(flags, _)| !flags.is_empty()) else {
            return Ok(text);
        };
        for target in self.targets {
            if !self.has_target_flags(&config, target)? {
                // JSON's strings are also TOML's.
                let general = serde_json::to_string(&general)?;
                text += &format!("[target.{target}]\nrustflags = {general}\n");
            }
        }
        Ok(text)
    }

    /// `build.rustflags`, with cargo's whole configuration, or `None` when nothing sets any flags.
    fn general_flags(&self) -> Result<Option<(Vec<String>, Value)>> {
        let from_env = flag_list(&(self.env)("CARGO_BUILD_RUSTFLAGS").into());
        let home = (self.env)("CARGO_HOME").map(PathBuf::from);
        let home = home.or_else(|| Some(std::env::home_dir()?.join(".cargo")));
        let folders = self.root.ancestors().map(|d| d.join(".cargo")).chain(home);
        let mut files = folders.flat_map(|d| [d.join("config.toml"), d.join("config")]);
        let may_set_flags = |text: String| text.contains("rustflags") || text.contains("include");
        if !files.any(|f| std::fs::read_to_string(f).is_ok_and(may_set_flags)) {
            return Ok((!from_env.is_empty()).then_some((from_env, Value::Null)));
        }
        // Cargo merges the files itself. The command is not stable yet, which `RUSTC_BOOTSTRAP` allows.
        let mut cmd = Command::new(cargo());
        cmd.current_dir(self.root)
            .env("RUSTC_BOOTSTRAP", "1")
            .args(["-Zunstable-options", "config", "get", "--format", "json"]);
        let config: Value = serde_json::from_slice(&output(&mut cmd)?)?;
        let mut flags = flag_list(&config["build"]["rustflags"]);
        flags.extend(from_env);
        Ok(Some((flags, config)))
    }

    fn has_target_flags(&self, config: &Value, target: &str) -> Result<bool> {
        let name = target.to_uppercase().replace(['-', '.'], "_");
        let variable = (self.env)(&format!("CARGO_TARGET_{name}_RUSTFLAGS"));
        if !flag_list(&variable.into()).is_empty() {
            return Ok(true);
        }
        let mut set = None;
        for (key, table) in config["target"].as_object().into_iter().flatten() {
            if flag_list(&table["rustflags"]).is_empty() {
                continue;
            }
            if key == target {
                return Ok(true);
            }
            if key.starts_with("cfg(") {
                if set.is_none() {
                    let mut cmd = Command::new("rustc");
                    cmd.current_dir(self.root)
                        .args(["--print", "cfg", "--target", target]);
                    set = Some(String::from_utf8(output(&mut cmd)?)?);
                }
                let set: Vec<&str> = set.iter().flat_map(|s| s.lines()).collect();
                if cfg_matches(key, &set) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}

/// Makes `cmd`, a cargo build, use the models in `stage`. `env` is the environment it runs in.
pub fn stage_command(cmd: &mut Command, stage: &Path, env: Env<'_>) {
    cmd.env(MODEL_STAGE_ENV, stage)
        .arg("--config")
        .arg(stage.join(MODEL_STAGE_CONFIG));
    // Either of these makes cargo ignore the flags in every config.
    if let Some(flags) = env("CARGO_ENCODED_RUSTFLAGS") {
        let ours = MODEL_STAGE_RUSTFLAGS.split(' ');
        let all: Vec<&str> = flags.split('\u{1f}').chain(ours).collect();
        let all: Vec<&str> = all.into_iter().filter(|f| !f.is_empty()).collect();
        cmd.env("CARGO_ENCODED_RUSTFLAGS", all.join("\u{1f}"));
    } else if let Some(flags) = env("RUSTFLAGS") {
        cmd.env("RUSTFLAGS", model_stage_rustflags(Some(&flags)));
    }
}

/// Stages a crate that the game uses: cooked when its sources are there, else as it was packed.
fn stage_used_crate(dir: &Path, out: &Path, profile: L3d2Profile) -> Result<()> {
    let manifest = std::fs::read_to_string(dir.join("assets.json")).ok();
    let models = match manifest.as_deref().map(crate::assets::read_manifest) {
        // The crate may use this file name for something else.
        None | Some(Err(_)) => None,
        Some(Ok(m)) => Some(m.models),
    };
    let has_sources =
        models.is_some_and(|m| !m.is_empty() && m.values().all(|s| dir.join(s.path()).is_file()));
    if has_sources {
        return stage_models_for_profile(dir, out, profile).map(|_| ());
    }
    let Ok(packed) = std::fs::read_dir(dir.join("packed/models")) else {
        return Ok(());
    };
    std::fs::create_dir_all(out)?;
    for entry in packed {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "l3d") {
            let name = path.file_name().context("a file has a name")?;
            std::fs::copy(&path, out.join(name))
                .with_context(|| format!("copy {}", path.display()))?;
        }
    }
    Ok(())
}

fn cargo() -> std::ffi::OsString {
    std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into())
}

fn output(cmd: &mut Command) -> Result<Vec<u8>> {
    let out = cmd
        .stdin(Stdio::null())
        .output()
        .with_context(|| format!("could not start {}", cmd.get_program().display()))?;
    let err = String::from_utf8_lossy(&out.stderr);
    ensure!(out.status.success(), "{cmd:?} failed:\n{}", err.trim());
    Ok(out.stdout)
}

/// Flags as cargo takes them: a list, or one text split at its spaces.
fn flag_list(value: &Value) -> Vec<String> {
    match value {
        Value::String(s) => s.split_whitespace().map(str::to_owned).collect(),
        Value::Array(all) => {
            let texts = all.iter().filter_map(Value::as_str);
            texts.map(str::to_owned).collect()
        }
        _ => Vec::new(),
    }
}

/// Whether `expr`, such as `cfg(all(unix, target_arch = "x86_64"))`, holds given the lines of `rustc --print cfg`.
fn cfg_matches(expr: &str, set: &[&str]) -> bool {
    let expr = expr.trim();
    let inside = |name: &str| {
        let rest = expr.strip_prefix(name)?.trim_start();
        rest.strip_prefix('(')?.strip_suffix(')')
    };
    if let Some(all) = inside("cfg").or_else(|| inside("all")) {
        return arguments(all).iter().all(|e| cfg_matches(e, set));
    }
    if let Some(any) = inside("any") {
        return arguments(any).iter().any(|e| cfg_matches(e, set));
    }
    if let Some(not) = inside("not") {
        return !cfg_matches(not, set);
    }
    match expr.split_once('=') {
        Some((key, value)) => set.contains(&format!("{}={}", key.trim(), value.trim()).as_str()),
        None => expr == "true" || set.contains(&expr),
    }
}

/// Splits at the commas outside any brackets.
fn arguments(list: &str) -> Vec<&str> {
    let mut depth = 0i32;
    let parts = list.split(|c: char| {
        depth += i32::from(c == '(') - i32::from(c == ')');
        c == ',' && depth == 0
    });
    parts.filter(|p| !p.trim().is_empty()).collect()
}
