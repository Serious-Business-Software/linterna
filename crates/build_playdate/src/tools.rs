//! Playdate SDK discovery and command invocation for `build_playdate`.

use crate::wrapper::PlaydateTarget;
use anyhow::{Context, Result, bail, ensure};
use builders::{GameInfo, Need, tools};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

const BUILD_ARGS: &str = "build --locked --release --message-format=json-render-diagnostics";
const WIN_POST: &str = "-link ws2_32.lib userenv.lib bcrypt.lib ntdll.lib";

/// External tools `build_playdate` checks and invokes. Injectable for deterministic testing.
#[derive(Clone, Debug)]
pub struct Tools {
    pub host_os: &'static str,
    pub sdk_dir: Option<PathBuf>,
    pub pdc: Option<PathBuf>,
    pub cc: PathBuf,
    pub cargo: PathBuf,
}

impl Default for Tools {
    fn default() -> Tools {
        let host_os = std::env::consts::OS;
        let sdk_dir = discover_sdk_dir();
        Tools {
            host_os,
            pdc: discover_pdc(sdk_dir.as_deref()),
            sdk_dir,
            cc: if host_os == "windows" { "cl" } else { "cc" }.into(),
            cargo: std::env::var_os("CARGO").map_or_else(|| "cargo".into(), PathBuf::from),
        }
    }
}

impl Tools {
    pub(crate) fn needs(&self, target: PlaydateTarget) -> Vec<Need> {
        let mut needs = Vec::new();
        if target == PlaydateTarget::Device {
            needs.push(Need::new(
                "Playdate bare-metal no_std device support (arm-none-eabi-gcc, thumbv7em-none-eabihf, and no_std core engine support)",
                "Set playdate_target = \"simulator\", or wait for no_std core engine support with arm-none-eabi-gcc and thumbv7em-none-eabihf.",
            ));
        }
        if !self
            .sdk_dir
            .as_deref()
            .is_some_and(|d| d.join("C_API/pd_api.h").is_file())
        {
            let fix = match self.host_os {
                "macos" => {
                    "Install with `brew install --cask playdate-simulator` or download from https://play.date/dev/ and set PLAYDATE_SDK_PATH."
                }
                _ => {
                    "Download the Playdate SDK from https://play.date/dev/ and set PLAYDATE_SDK_PATH."
                }
            };
            needs.push(Need::new("Playdate SDK (C_API/pd_api.h)", fix));
        }
        if !self.pdc.as_deref().is_some_and(has_program) {
            let fix = "Install the Playdate SDK from https://play.date/dev/ and ensure <PLAYDATE_SDK_PATH>/bin/pdc is available.";
            needs.push(Need::new("Playdate compiler (pdc)", fix));
        }
        if !has_program(&self.cc) {
            let fix = match self.host_os {
                "macos" => "Install Xcode Command Line Tools with `xcode-select --install`.",
                "windows" => "Install Visual Studio C++ Build Tools (cl.exe).",
                _ => "Install a C compiler (`cc`, `gcc`, or `clang`) with your package manager.",
            };
            needs.push(Need::new(
                format!("C compiler ({})", self.cc.display()),
                fix,
            ));
        }
        needs
    }

    pub(crate) fn build_staticlib(&self, game: &GameInfo, rust: &Path) -> Result<PathBuf> {
        let lock = game.root.join("Cargo.lock");
        if lock.is_file() {
            std::fs::copy(&lock, rust.join("Cargo.lock"))?;
        }
        let cargo = |args: &str, lbl| {
            let mut c = Command::new(&self.cargo);
            run(c.current_dir(rust).args(args.split_whitespace()), lbl)
        };
        cargo("metadata --format-version 1", "cargo metadata")?;
        let out = cargo(BUILD_ARGS, "Playdate staticlib")?;
        let name = format!("{}_playdate", game.package.replace('-', "_"));
        let (ext, file) = match self.host_os {
            "windows" => ("lib", format!("{name}.lib")),
            _ => ("a", format!("lib{name}.a")),
        };
        let lib =
            parse_lib(&out, &name, ext).unwrap_or_else(|| rust.join("target/release").join(file));
        ensure!(lib.is_file(), "missing built staticlib {}", lib.display());
        Ok(lib)
    }

    pub(crate) fn compile_and_pack(&self, paths: (&Path, &Path, &Path, &Path)) -> Result<()> {
        let (shim, lib, src, pdx) = paths;
        let sdk = self
            .sdk_dir
            .as_deref()
            .filter(|d| d.join("C_API/pd_api.h").is_file());
        let sdk = sdk.context("Playdate SDK not found")?;
        let pdc = self
            .pdc
            .as_deref()
            .context("Playdate compiler (pdc) not found")?;
        let (name, pre, post) = match self.host_os {
            "macos" => ("pdex.dylib", "-dynamiclib", "-lm"),
            "linux" => ("pdex.so", "-shared -fPIC", "-lm -lpthread -ldl"),
            "windows" => ("pdex.dll", "-nologo -LD -D_WINDLL", WIN_POST),
            other => bail!("unsupported host OS {other:?} for Playdate simulator build"),
        };
        let out = src.join(name);
        let mut cc = Command::new(&self.cc);
        cc.args(pre.split_whitespace())
            .args(["-O2", "-DTARGET_SIMULATOR=1", "-DTARGET_EXTENSION=1"])
            .arg(format!("-I{}", sdk.join("C_API").display()))
            .args([shim, lib]);
        if self.host_os == "windows" {
            cc.arg(format!("-Fe:{}", out.display()));
        } else {
            cc.arg("-o").arg(&out);
        }
        run(cc.args(post.split_whitespace()), "C shim compilation")?;
        ensure!(out.is_file(), "missing compiled shim {}", out.display());
        run(Command::new(pdc).args([src, pdx]), "pdc")?;
        ensure!(pdx.is_dir(), "pdc did not create {}", pdx.display());
        Ok(())
    }
}

/// Discovers the Playdate SDK root from `PLAYDATE_SDK_PATH` or `$HOME/Developer/PlaydateSDK`.
pub fn discover_sdk_dir() -> Option<PathBuf> {
    let env = std::env::var_os("PLAYDATE_SDK_PATH")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    let dev = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(|h| PathBuf::from(h).join("Developer/PlaydateSDK"));
    [env, dev]
        .into_iter()
        .flatten()
        .find(|d| d.join("C_API/pd_api.h").is_file())
}

/// Discovers `pdc` in `<sdk>/bin/pdc` or on `PATH`.
pub fn discover_pdc(sdk_dir: Option<&Path>) -> Option<PathBuf> {
    let in_sdk = ["pdc", "pdc.exe"].iter().find_map(|n| {
        sdk_dir
            .map(|s| s.join("bin").join(n))
            .filter(|p| p.is_file())
    });
    in_sdk
        .or_else(|| tools::on_path("pdc"))
        .or_else(|| tools::on_path("pdc.exe"))
}

fn has_program(p: &Path) -> bool {
    if p.components().count() > 1 {
        return p.is_file();
    }
    p.to_str().is_some_and(|n| {
        tools::on_path(n).is_some() || tools::on_path(&format!("{n}.exe")).is_some()
    })
}

fn run(cmd: &mut Command, label: &str) -> Result<Vec<u8>> {
    let out = cmd.output().with_context(|| format!("starting {label}"))?;
    let (st, err) = (out.status, String::from_utf8_lossy(&out.stderr));
    ensure!(st.success(), "{label} failed ({st}):\n{}", err.trim());
    Ok(out.stdout)
}

fn parse_lib(stdout: &[u8], name: &str, ext: &str) -> Option<PathBuf> {
    let pick = |line: &str| {
        let m: Value = serde_json::from_str(line).ok()?;
        let ok = m["reason"] == "compiler-artifact" && m["target"]["name"] == name;
        let files = ok.then(|| m["filenames"].as_array())??;
        files
            .iter()
            .filter_map(Value::as_str)
            .map(PathBuf::from)
            .find(|p| p.extension() == Some(ext.as_ref()))
    };
    std::str::from_utf8(stdout)
        .ok()?
        .lines()
        .filter_map(pick)
        .next_back()
}
