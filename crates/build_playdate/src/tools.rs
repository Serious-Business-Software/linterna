//! What a Playdate release needs on this machine, and the run of the project that makes it.

use anyhow::{Context, Result, ensure};
use builders::{GameInfo, Need, tools};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The variable with the folder of the project that adapts `handheld` to the device.
pub const PROJECT: &str = "LINTERNA_PLAYDATE_PROJECT";
/// What this crate writes in its request, and the number in the project's `builder.json`.
pub const INTERFACE: u64 = 1;

const KIT: &str = "PLAYDATE_SDK_PATH";
pub(crate) const TARGET: &str = "thumbv7em-none-eabihf";

/// What a release uses of this machine.
#[derive(Clone, Debug)]
pub struct Tools {
    pub host_os: &'static str,
    /// The value of [`PROJECT`].
    pub project: Option<PathBuf>,
    /// The folder of the Playdate SDK.
    pub kit: Option<PathBuf>,
    /// What the Rust toolchain of the project in this folder lacks.
    pub toolchain: fn(&Path) -> Vec<Need>,
}

impl Default for Tools {
    fn default() -> Tools {
        let set = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
        let home = || Some(PathBuf::from(set("HOME")?).join("Developer/PlaydateSDK"));
        Tools {
            host_os: std::env::consts::OS,
            project: set(PROJECT).map(PathBuf::from),
            kit: set(KIT)
                .map(PathBuf::from)
                .or_else(|| home().filter(|kit| is_kit(kit))),
            toolchain,
        }
    }
}

fn is_kit(folder: &Path) -> bool {
    ["C_API/pd_api.h", "bin/pdc"]
        .iter()
        .all(|file| folder.join(file).is_file())
}

fn toolchain(project: &Path) -> Vec<Need> {
    let mut needs: Vec<Need> = tools::rust_target_for_script(project, TARGET)
        .into_iter()
        .collect();
    // Beside the libraries for this computer are the tools of the component.
    let mut rustc = Command::new("rustc");
    rustc.current_dir(project).env_remove("RUSTUP_TOOLCHAIN");
    let output = rustc.args(["--print", "target-libdir"]).output();
    let libraries = output.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    if !libraries.is_ok_and(|at| Path::new(&at).with_file_name("bin/llc").is_file()) {
        let fix = format!(
            "In {}, run `rustup component add llvm-tools`.",
            project.display()
        );
        needs.push(Need::new("Rust's llvm-tools component", fix));
    }
    needs
}

impl Tools {
    pub(crate) fn needs(&self) -> Vec<Need> {
        let mut needs = Vec::new();
        if self.host_os != "macos" {
            let fix = "Release for Playdate there; the project builds the simulator's part with Xcode's tools.";
            needs.push(Need::new("A Mac", fix));
        }
        match self.project() {
            Ok(project) => needs.extend((self.toolchain)(project)),
            Err(need) => needs.push(need),
        }
        if !self.kit.as_deref().is_some_and(is_kit) {
            let what = match &self.kit {
                Some(kit) => format!("The Playdate SDK, which is not in {}", kit.display()),
                None => "The Playdate SDK".into(),
            };
            let fix = format!(
                "Install it from https://play.date/dev and set {KIT} to its folder, the one with C_API in it."
            );
            needs.push(Need::new(what, fix));
        }
        needs
    }

    /// The project, if it takes the requests of this crate.
    fn project(&self) -> Result<&Path, Need> {
        let fix = format!("Set {PROJECT} to the folder of the linterna-playdate project.");
        let what = "The project that runs games on a Playdate";
        let Some(project) = self.project.as_deref() else {
            return Err(Need::new(what, fix));
        };
        let Ok(text) = std::fs::read_to_string(project.join("builder.json")) else {
            let what = format!("{what}: there is no builder.json in {}", project.display());
            return Err(Need::new(what, fix));
        };
        let theirs = serde_json::from_str::<Value>(&text).unwrap_or_default()["interface"].clone();
        if theirs != INTERFACE {
            let what = format!(
                "A Playdate project with interface {INTERFACE}; the one in {} has {theirs}",
                project.display()
            );
            return Err(Need::new(
                what,
                "Bring the engine and that project up to date.",
            ));
        }
        Ok(project)
    }

    /// Has the project carry out the request in `file`.
    pub(crate) fn package(&self, file: &Path) -> Result<()> {
        let project = self.project();
        let project = project.map_err(|need| anyhow::anyhow!("{}. {}", need.what, need.fix))?;
        let mut cargo = Command::new("cargo");
        cargo
            .current_dir(project)
            .args("run --quiet --locked -p package_game --".split(' '));
        // The project has its own toolchain, and settings of its own for the compiler.
        for theirs in [
            "RUSTUP_TOOLCHAIN",
            "CARGO",
            "CARGO_TARGET_DIR",
            "CARGO_BUILD_TARGET",
            "RUSTFLAGS",
            "CARGO_ENCODED_RUSTFLAGS",
        ] {
            cargo.env_remove(theirs);
        }
        if let Some(kit) = &self.kit {
            cargo.env(KIT, kit);
        }
        let status = cargo.arg(file).status().context("could not start cargo")?;
        ensure!(
            status.success(),
            "the project in {} could not package the game ({status}); it says why above",
            project.display()
        );
        Ok(())
    }
}

/// Where the game has `handheld` from, as the keys of a dependency.
pub(crate) fn handheld(game: &GameInfo) -> Result<String> {
    let all = metadata(game)?;
    let packages = all["packages"].as_array();
    let handheld = packages.and_then(|all| all.iter().find(|p| p["name"] == "handheld"));
    let handheld = handheld.with_context(|| format!("{} does not use handheld", game.package))?;
    let folder = handheld["manifest_path"].as_str().map(Path::new);
    let folder = folder
        .and_then(Path::parent)
        .context("handheld has no folder")?;
    devtools::engine_source::keys(handheld["source"].as_str(), &folder.to_string_lossy())
}

/// Every package that the game's repository is built from, by its `Cargo.lock`.
pub(crate) fn metadata(game: &GameInfo) -> Result<Value> {
    let output = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .current_dir(&game.root)
        .args(["metadata", "--locked", "--format-version", "1"])
        .stderr(Stdio::inherit())
        .output()
        .context("could not start cargo")?;
    ensure!(
        output.status.success(),
        "cargo metadata failed ({})",
        output.status
    );
    Ok(serde_json::from_slice(&output.stdout)?)
}
