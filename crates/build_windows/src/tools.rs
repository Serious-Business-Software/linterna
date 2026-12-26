//! Tool discovery, rustflags assembly, and Cargo invocation for Windows builds.

use anyhow::{Context, Result, ensure};
use builders::{GameInfo, Need, tools};
use devtools::models3d_pack::{MODEL_STAGE_ENV, model_stage_rustflags};
use serde_json::Value;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

const HOMEBREW_LLVM: [&str; 2] = ["/opt/homebrew/opt/llvm/bin", "/usr/local/opt/llvm/bin"];
const HOMEBREW_LLD: [&str; 2] = ["/opt/homebrew/opt/lld/bin", "/usr/local/opt/lld/bin"];

/// External tools `build_windows` checks and invokes. Injectable for deterministic testing.
#[derive(Clone, Debug)]
pub struct Tools {
    pub host_os: &'static str,
    pub cargo: PathBuf,
    pub cargo_xwin: PathBuf,
    pub llvm_bin: Option<PathBuf>,
    pub target_installed: Option<fn(&Path, &str) -> bool>,
}

impl Default for Tools {
    fn default() -> Tools {
        Tools {
            host_os: std::env::consts::OS,
            cargo: std::env::var_os("CARGO").map_or_else(|| "cargo".into(), PathBuf::from),
            cargo_xwin: "cargo-xwin".into(),
            llvm_bin: discover_llvm_bin(),
            target_installed: None,
        }
    }
}

impl Tools {
    pub(crate) fn needs(&self, game: &GameInfo, targets: &[(&str, &str)]) -> Vec<Need> {
        let mut needs: Vec<Need> = targets
            .iter()
            .filter_map(|&(t, _)| match self.target_installed {
                Some(ok) if !ok(&game.root, t) => Some(Need::new(
                    format!("Rust's {t} target"),
                    format!("In the repository, run `rustup target add {t}`."),
                )),
                Some(_) => None,
                None => tools::rust_target(&game.root, t),
            })
            .collect();
        if self.host_os == "windows" {
            return needs;
        }
        if !has_program(&self.cargo_xwin) {
            let fix = "Install it with `cargo install cargo-xwin --locked`.";
            needs.push(Need::new("cargo-xwin (Windows MSVC cross-compiler)", fix));
        }
        let has_llvm = self.llvm_bin.as_deref().is_some_and(|dir| {
            dir_has_tool(dir, "clang-cl") && discover_lld_bin(Some(dir)).is_some()
        });
        if !has_llvm {
            let fix = match self.host_os {
                "macos" => "Install LLVM with `brew install llvm lld`.",
                _ => "Install `lld`, `clang`, and `llvm` with your system package manager.",
            };
            needs.push(Need::new("LLVM tools (lld-link and clang-cl)", fix));
        }
        needs
    }

    pub(crate) fn build_exe(
        &self,
        game: &GameInfo,
        target: &str,
        flags: (bool, bool),
        model_stage: Option<&Path>,
    ) -> Result<PathBuf> {
        let mut cmd = Command::new(&self.cargo);
        cmd.current_dir(&game.root);
        if self.host_os != "windows" {
            cmd.arg("xwin");
            let mut path_val = std::env::var_os("PATH");
            if let Some(lld_dir) = discover_lld_bin(self.llvm_bin.as_deref())
                && self.llvm_bin.as_deref() != Some(lld_dir.as_path())
            {
                path_val = Some(prepend_path(&lld_dir, path_val)?);
            }
            if let Some(dir) = &self.llvm_bin {
                path_val = Some(prepend_path(dir, path_val)?);
            }
            if let Some(p) = path_val {
                cmd.env("PATH", p);
            }
        }
        let pkg = game.package.as_str();
        cmd.args(["build", "--locked", "--release", "-p", pkg, "--bin", pkg]);
        cmd.args([
            "--target",
            target,
            "--message-format=json-render-diagnostics",
        ]);
        let key = rustflags_env_key(target);
        let cur = std::env::var(&key)
            .ok()
            .or_else(|| model_stage.and_then(|_| std::env::var("RUSTFLAGS").ok()));
        let rf = merged_rustflags(cur.as_deref(), flags.0, flags.1);
        let rf = match (model_stage, rf) {
            (Some(_), prev) => Some(model_stage_rustflags(prev.as_deref())),
            (None, prev) => prev,
        };
        if let Some(rf) = rf {
            cmd.env(&key, rf);
        }
        if let Some(stage_dir) = model_stage {
            cmd.env(MODEL_STAGE_ENV, stage_dir);
        }
        let out = cmd
            .output()
            .with_context(|| format!("starting {}", self.cargo.display()))?;
        let stderr = String::from_utf8_lossy(&out.stderr);
        let msg = format!(
            "Windows build for {target} failed ({}):\n{}",
            out.status,
            stderr.trim()
        );
        ensure!(out.status.success(), "{msg}");
        let exe = parse_exe(&out.stdout, pkg)
            .unwrap_or_else(|| game.root.join(format!("target/{target}/release/{pkg}.exe")));
        ensure!(exe.is_file(), "missing built binary {}", exe.display());
        Ok(exe)
    }
}

/// Finds the `clang-cl` bin directory across `PATH` and keg-only Homebrew LLVM/LLD when both
/// `clang-cl` and `lld-link` are installed (even in separate Homebrew formulae).
pub fn discover_llvm_bin() -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .iter()
        .flat_map(std::env::split_paths)
        .collect();
    dirs.extend(HOMEBREW_LLVM.iter().map(PathBuf::from));
    dirs.extend(HOMEBREW_LLD.iter().map(PathBuf::from));
    discover_llvm_in(&dirs)
}

/// Returns the first directory in `dirs` containing `clang-cl`, provided `lld-link` is also
/// present in some directory of `dirs`.
pub fn discover_llvm_in(dirs: &[PathBuf]) -> Option<PathBuf> {
    let has_lld = dirs.iter().any(|d| dir_has_tool(d, "lld-link"));
    has_lld
        .then(|| dirs.iter().find(|d| dir_has_tool(d, "clang-cl")).cloned())
        .flatten()
}

fn discover_lld_bin(extra: Option<&Path>) -> Option<PathBuf> {
    let path = std::env::var_os("PATH");
    extra
        .map(Path::to_path_buf)
        .into_iter()
        .chain(path.iter().flat_map(std::env::split_paths))
        .chain(HOMEBREW_LLD.iter().map(PathBuf::from))
        .find(|d| dir_has_tool(d, "lld-link"))
}

fn dir_has_tool(dir: &Path, name: &str) -> bool {
    dir.join(name).is_file() || dir.join(format!("{name}.exe")).is_file()
}

fn has_program(program: &Path) -> bool {
    if program.components().count() > 1 {
        return program.is_file();
    }
    let found =
        |n: &str| tools::on_path(n).is_some() || tools::on_path(&format!("{n}.exe")).is_some();
    program.to_str().is_some_and(found)
}

/// Cargo's target-specific `RUSTFLAGS` environment variable name for `target`.
pub fn rustflags_env_key(target: &str) -> String {
    let upper = target.to_ascii_uppercase().replace('-', "_");
    format!("CARGO_TARGET_{upper}_RUSTFLAGS")
}

/// Appends Windows CRT and subsystem linker flags onto any `existing` target rustflags value.
pub fn merged_rustflags(existing: Option<&str>, console: bool, static_crt: bool) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(prev) = existing.map(str::trim).filter(|s| !s.is_empty()) {
        parts.push(prev);
    }
    if static_crt {
        parts.push("-C target-feature=+crt-static");
    }
    if !console {
        parts.push("-C link-arg=/SUBSYSTEM:WINDOWS -C link-arg=/ENTRY:mainCRTStartup");
    }
    (!parts.is_empty()).then(|| parts.join(" "))
}

/// Prepends `dir` to `current` (`PATH`-style list).
pub fn prepend_path(dir: &Path, current: Option<OsString>) -> Result<OsString> {
    let dirs =
        std::iter::once(dir.to_path_buf()).chain(current.iter().flat_map(std::env::split_paths));
    std::env::join_paths(dirs).context("joining PATH with LLVM bin directory")
}

fn parse_exe(stdout: &[u8], pkg: &str) -> Option<PathBuf> {
    std::str::from_utf8(stdout)
        .ok()?
        .lines()
        .filter_map(|line| {
            let m: Value = serde_json::from_str(line).ok()?;
            (m["reason"] == "compiler-artifact" && m["target"]["name"] == pkg)
                .then(|| m["executable"].as_str().map(PathBuf::from))?
        })
        .next_back()
}
