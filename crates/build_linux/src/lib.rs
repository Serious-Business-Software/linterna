//! The Linux builder: packages a Linterna game as a portable `.tar.gz` archive with Unix `0o755` permissions,
//! `version.json`, and any `videos/` listed in `assets.json`.
#![forbid(unsafe_code)]

pub mod archive;
pub mod deb;
mod packages;
pub mod sysroot;
mod tools;

pub use tools::Tools;

use anyhow::{Context, Result, ensure};
use builders::{Artifact, Builder, GameInfo, Need, Release};
use devtools::model_stage::{ModelStage, process_env};
use devtools::models3d_pack::L3d2Profile;
use packages::PackageConfig;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

const TARGETS: [&str; 2] = ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"];
const DEFAULT_GLIBC: &str = "2.28";

/// Builds portable `.tar.gz` Linux releases natively or via `cargo-zigbuild` with synthesized ABI-versioned stubs.
#[derive(Clone, Debug, Default)]
pub struct Linux {
    tools: Tools,
    appimagetool: Option<PathBuf>,
}

impl Linux {
    /// Creates a Linux builder using the supplied `tools` (primarily for deterministic testing).
    pub fn with_tools(tools: Tools) -> Linux {
        Linux {
            tools,
            appimagetool: None,
        }
    }

    /// Overrides the `appimagetool` executable path used when `"appimage"` is in `linux_formats`.
    pub fn with_appimagetool(mut self, path: impl Into<PathBuf>) -> Linux {
        self.appimagetool = Some(path.into());
        self
    }
}

fn parse_config(game: &GameInfo) -> Result<(Vec<String>, String, bool)> {
    let targets = match game.setting("linux_targets") {
        None => vec![TARGETS[0].to_string()],
        Some(value) => {
            let list = value.as_array().context("linux_targets must be an array")?;
            ensure!(!list.is_empty(), "linux_targets must not be empty");
            let (mut seen, mut out) = (BTreeSet::new(), Vec::with_capacity(list.len()));
            for item in list {
                let t = item.as_str().context("linux_targets must hold strings")?;
                ensure!(TARGETS.contains(&t), "unsupported linux_targets {t:?}");
                ensure!(seen.insert(t), "duplicate linux_targets {t:?}");
                out.push(t.to_string());
            }
            out
        }
    };
    let (glibc, explicit) = match game.setting("linux_glibc") {
        None => (DEFAULT_GLIBC.to_string(), false),
        Some(value) => {
            let s = value.as_str().context("linux_glibc must be a string")?;
            let (maj, min) = s.split_once('.').context("linux_glibc must be `M.N`")?;
            let ok = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
            ensure!(ok(maj) && ok(min), "linux_glibc {s:?} must be two integers");
            let ver = (maj.parse::<u32>()?, min.parse::<u32>()?);
            ensure!(ver >= (2, 17), "linux_glibc {s:?} must be at least 2.17");
            (s.to_string(), true)
        }
    };
    Ok((targets, glibc, explicit))
}

impl Builder for Linux {
    fn platform(&self) -> &str {
        "linux"
    }

    fn needs(&self, game: &GameInfo, _: &Release) -> Vec<Need> {
        let (targets, _, explicit) = match parse_config(game) {
            Ok(cfg) => cfg,
            Err(e) => return vec![Need::new(e.to_string(), "Fix it in Cargo.toml.")],
        };
        let pkg = match PackageConfig::parse(game) {
            Ok(pkg) => pkg,
            Err(e) => return vec![Need::new(e.to_string(), "Fix it in Cargo.toml.")],
        };
        let (mut needs, mut any_zig, mut any_native) = (Vec::new(), false, false);
        for target in &targets {
            needs.extend(self.tools.check_target(&game.root, target));
            let zig = self.tools.use_zig_mode(target, explicit);
            any_zig |= zig;
            any_native |= !zig;
        }
        let pc = self.tools.resolved_pkg_config();
        let os = self.tools.host_os;
        if any_zig && tools::resolve_program(&self.tools.zig).is_none() {
            let fix = match os {
                "macos" => "Install Zig: `brew install zig` or https://ziglang.org/download/.",
                _ => "Install Zig from https://ziglang.org/download/ and add `zig` to PATH.",
            };
            needs.push(Need::new("zig compiler", fix));
        }
        if any_zig && tools::resolve_program(&self.tools.cargo_zigbuild).is_none() {
            let fix = "Run `cargo install cargo-zigbuild --locked`.";
            needs.push(Need::new("cargo-zigbuild", fix));
        }
        if (any_zig || any_native) && pc.is_none() {
            let fix = match os {
                "macos" => "Install `pkgconf` with `brew install pkgconf`.",
                "linux" => "Install `pkg-config` (e.g. `sudo apt install pkg-config`).",
                _ => "Install `pkg-config` or `pkgconf` and add it to PATH.",
            };
            needs.push(Need::new("pkg-config (or pkgconf)", fix));
        }
        if any_native && let Some(pc) = &pc {
            for (lib, pkg) in [("alsa", "libasound2-dev"), ("libudev", "libudev-dev")] {
                let mut cmd = std::process::Command::new(pc);
                if !cmd
                    .args(["--exists", lib])
                    .status()
                    .is_ok_and(|s| s.success())
                {
                    let fix = format!("Install `{pkg}` (or install `zig` and `cargo-zigbuild`).");
                    needs.push(Need::new(format!("Linux development library `{lib}`"), fix));
                }
            }
        }
        if let Some(need) = pkg.appimage_need(self.appimagetool.as_deref()) {
            needs.push(need);
        }
        needs
    }

    fn prepare(&self, game: &GameInfo, _: &Release) -> Result<()> {
        parse_config(game)?;
        PackageConfig::parse(game).map(|_| ())
    }

    fn build(&self, game: &GameInfo, release: &Release, out: &Path) -> Result<Vec<Artifact>> {
        let (targets, glibc, explicit) = parse_config(game)?;
        let pkg = PackageConfig::parse(game)?;
        let video_root = game.dir.join("videos");
        let mut videos = Vec::new();
        for clip in devtools::assets::video_files_in(&game.dir)? {
            let rel = clip.strip_prefix(&video_root)?;
            let bytes = fs::read(&clip).with_context(|| format!("reading {}", clip.display()))?;
            videos.push((rel.to_string_lossy().replace('\\', "/"), bytes));
        }
        let mut artifacts = Vec::with_capacity(targets.len());
        let (name, version, build_num) = (game.name(), &release.version, release.build);
        let triples: Vec<&str> = targets.iter().map(|t| t.as_ref()).collect();
        let model_stage = ModelStage {
            root: &game.root,
            package: &game.package,
            dir: &game.dir,
            profile: L3d2Profile::DesktopBc,
            targets: &triples,
            env: &process_env,
        }
        .write()?;
        for target in &targets {
            let zig = self.tools.use_zig_mode(target, explicit);
            let exe = self
                .tools
                .build_binary(game, target, &glibc, zig, model_stage.as_deref())?;
            let bin = fs::read(&exe).with_context(|| format!("reading {}", exe.display()))?;
            let arch = tools::target_arch(target)?;
            let stem = format!("{name}-{version}-{build_num}-linux-{arch}");
            let ver = serde_json::json!({"version": version, "build": build_num, "target": target});
            let ver_bytes = format!("{ver}\n").into_bytes();
            let args = (target.as_str(), arch, glibc.as_str(), stem.as_str());
            let data = (bin.as_slice(), ver_bytes.as_slice(), videos.as_slice());
            let out_cfg = (self.appimagetool.as_deref(), out);
            artifacts.extend(pkg.emit(game, release, args, data, out_cfg)?);
        }
        Ok(artifacts)
    }
}
