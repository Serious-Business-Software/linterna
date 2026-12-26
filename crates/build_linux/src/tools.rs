//! Host detection, tool lookup, and Cargo build invocation for `build_linux`.

use crate::sysroot;
use anyhow::{Context, Result, bail, ensure};
use builders::{GameInfo, Need, tools as btools};
use devtools::models3d_pack::{MODEL_STAGE_ENV, model_stage_rustflags};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Programs and host facts used by [`crate::Linux`]; tests override fields to avoid real cross-compilers.
#[derive(Clone, Debug)]
pub struct Tools {
    pub host_os: &'static str,
    pub host_arch: &'static str,
    pub cargo: PathBuf,
    pub zig: PathBuf,
    pub cargo_zigbuild: PathBuf,
    pub pkg_config: Option<PathBuf>,
    pub target_installed: Option<fn(&Path, &str) -> bool>,
}

impl Default for Tools {
    fn default() -> Tools {
        let cargo = std::env::var_os("CARGO").map_or_else(|| "cargo".into(), PathBuf::from);
        Tools {
            host_os: std::env::consts::OS,
            host_arch: std::env::consts::ARCH,
            cargo,
            zig: "zig".into(),
            cargo_zigbuild: "cargo-zigbuild".into(),
            pkg_config: ["pkg-config", "pkgconf"]
                .into_iter()
                .find_map(|p| resolve_program(Path::new(p))),
            target_installed: None,
        }
    }
}

impl Tools {
    pub(crate) fn resolved_pkg_config(&self) -> Option<PathBuf> {
        self.pkg_config.as_deref().and_then(resolve_program)
    }

    pub(crate) fn use_zig_mode(&self, target: &str, explicit_glibc: bool) -> bool {
        let has_zig =
            resolve_program(&self.zig).is_some() && resolve_program(&self.cargo_zigbuild).is_some();
        self.host_os != "linux"
            || target_arch(target).ok() != Some(self.host_arch)
            || explicit_glibc
            || has_zig
    }

    pub(crate) fn check_target(&self, root: &Path, target: &str) -> Option<Need> {
        let Some(check) = self.target_installed else {
            return btools::rust_target(root, target);
        };
        let fix = format!("In the repository, run `rustup target add {target}`.");
        (!check(root, target)).then(|| Need::new(format!("Rust's {target} target"), fix))
    }

    pub(crate) fn build_binary(
        &self,
        game: &GameInfo,
        target: &str,
        glibc: &str,
        zig: bool,
        model_stage: Option<&Path>,
    ) -> Result<PathBuf> {
        let mut cmd = Command::new(&self.cargo);
        cmd.current_dir(&game.root);
        let (sub, target_arg) = if zig {
            let sys = sysroot::ensure(&game.root.join("target"), target, &self.zig)?;
            let pc = self
                .resolved_pkg_config()
                .context("pkg-config (or pkgconf) not found")?;
            let key = target.replace('-', "_");
            cmd.env("PKG_CONFIG", pc)
                .env("PKG_CONFIG_ALLOW_CROSS", "1")
                .env(format!("PKG_CONFIG_LIBDIR_{key}"), &sys.pkgconfig_dir);
            for k in ["PKG_CONFIG_PATH", "PKG_CONFIG_SYSROOT_DIR"] {
                cmd.env_remove(k)
                    .env_remove(format!("{k}_{key}"))
                    .env_remove(format!("{k}_{target}"))
                    .env_remove(format!("TARGET_{k}"));
            }
            ("zigbuild", format!("{target}.{glibc}"))
        } else {
            ("build", target.to_string())
        };
        if let Some(stage_dir) = model_stage {
            let upper = target.to_ascii_uppercase().replace('-', "_");
            let rf_key = format!("CARGO_TARGET_{upper}_RUSTFLAGS");
            let existing = std::env::var(&rf_key)
                .ok()
                .or_else(|| std::env::var("RUSTFLAGS").ok());
            cmd.env(MODEL_STAGE_ENV, stage_dir)
                .env(&rf_key, model_stage_rustflags(existing.as_deref()));
        }
        let pkg = &game.package;
        let out = cmd
            .args([sub, "--locked", "--release", "-p", pkg, "--bin", pkg])
            .args(["--target", &target_arg])
            .arg("--message-format=json-render-diagnostics")
            .output()
            .with_context(|| format!("running {} for {target}", self.cargo.display()))?;
        let (st, err) = (out.status, String::from_utf8_lossy(&out.stderr));
        let msg = err.trim();
        ensure!(st.success(), "cargo {sub} for {target} ({st}):\n{msg}");
        let fallback = game.root.join(format!("target/{target}/release/{pkg}"));
        let exe = parse_executable(&out.stdout, pkg).unwrap_or(fallback);
        ensure!(exe.is_file(), "built binary not found at {}", exe.display());
        Ok(exe)
    }
}

pub(crate) fn target_arch(target: &str) -> Result<&'static str> {
    match target {
        "x86_64-unknown-linux-gnu" => Ok("x86_64"),
        "aarch64-unknown-linux-gnu" => Ok("aarch64"),
        _ => bail!("unsupported Linux target: {target}"),
    }
}

pub(crate) fn resolve_program(path: &Path) -> Option<PathBuf> {
    if path.components().count() > 1 {
        let exe = path.with_extension("exe");
        return path
            .is_file()
            .then(|| path.to_path_buf())
            .or_else(|| (cfg!(windows) && exe.is_file()).then_some(exe));
    }
    let name = path.to_str()?;
    btools::on_path(name).or_else(|| {
        cfg!(windows)
            .then(|| btools::on_path(&format!("{name}.exe")))
            .flatten()
    })
}

fn parse_executable(stdout: &[u8], pkg: &str) -> Option<PathBuf> {
    let mut found = None;
    for line in String::from_utf8_lossy(stdout).lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if v["reason"] == "compiler-artifact"
            && v["target"]["name"] == pkg
            && let Some(p) = v["executable"].as_str().filter(|s| !s.is_empty())
        {
            found = Some(PathBuf::from(p));
        }
    }
    found
}
