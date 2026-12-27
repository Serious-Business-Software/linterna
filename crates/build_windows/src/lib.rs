//! The Windows builder: a game packaged as a portable `.zip` archive containing its MSVC
//! executable, `version.json`, and any `videos/` clips.
#![forbid(unsafe_code)]

pub mod archive;
mod installer;
pub mod resources;
mod signer;
pub mod signing;
pub mod tools;
pub use tools::Tools;

use crate::archive::{ZipEntry, write_zip};
use crate::resources::{ResourceSpec, write_res};
use anyhow::{Context, Result, bail, ensure};
use builders::{Artifact, Builder, GameInfo, Need, Release, Signing};
use devtools::model_stage::{ModelStage, process_env};
use devtools::models3d_pack::L3d2Profile;
use signer::Signer;
use signing::SigningConfig;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

const TARGETS: [(&str, &str); 2] = [
    ("x86_64-pc-windows-msvc", "x86_64"),
    ("aarch64-pc-windows-msvc", "aarch64"),
];

/// Builds a game as portable Windows MSVC `.zip` archives.
#[derive(Clone, Debug, Default)]
pub struct Windows {
    tools: Tools,
    signer: Option<PathBuf>,
    makensis: Option<PathBuf>,
}

impl Windows {
    /// Returns a Windows builder configured with explicit [`Tools`].
    pub fn with_tools(tools: Tools) -> Windows {
        Windows {
            tools,
            signer: None,
            makensis: None,
        }
    }

    /// The same builder with this `signtool` (on Windows) or `osslsigncode` (elsewhere).
    pub fn with_signer(mut self, program: impl Into<PathBuf>) -> Windows {
        self.signer = Some(program.into());
        self
    }

    /// The same builder with this `makensis`.
    pub fn with_makensis(mut self, program: impl Into<PathBuf>) -> Windows {
        self.makensis = Some(program.into());
        self
    }

    fn signer_name(&self) -> &'static str {
        match self.tools.host_os {
            "windows" => "signtool",
            _ => "osslsigncode",
        }
    }

    fn signer(&self) -> PathBuf {
        let program = self.signer.clone();
        program.unwrap_or_else(|| self.signer_name().into())
    }
}

struct Config {
    targets: Vec<(&'static str, &'static str)>,
    console: bool,
    static_crt: bool,
    icon: Option<PathBuf>,
    company: String,
    description: String,
    sign: bool,
    zip: bool,
    installer: bool,
}

fn parse_config(game: &GameInfo) -> Result<Config> {
    let targets = parse_targets(game)?;
    let console = match game.setting("windows_console") {
        None => false,
        Some(v) => v.as_bool().context("windows_console must be a boolean")?,
    };
    let static_crt = match game.setting("windows_crt") {
        None => true,
        Some(v) if v.as_str() == Some("static") => true,
        Some(v) if v.as_str() == Some("dynamic") => false,
        Some(_) => bail!("windows_crt must be \"static\" or \"dynamic\""),
    };
    let str_opt = |k: &str| {
        game.setting(k)
            .map(|v| v.as_str().with_context(|| format!("{k} must be a string")))
            .transpose()
    };
    let icon = str_opt("windows_icon")?
        .map(|s| resolve_icon(game, s))
        .transpose()?;
    let company = str_opt("windows_company")?.unwrap_or_default().into();
    let description = str_opt("windows_description")?
        .unwrap_or(&game.display_name)
        .into();
    let sign = match game.setting("windows_sign") {
        None => false,
        Some(v) => v.as_bool().context("windows_sign must be true or false")?,
    };
    let (zip, installer) = match str_opt("windows_installer")? {
        None | Some("zip") => (true, false),
        Some("nsis") => (false, true),
        Some("both") => (true, true),
        Some(_) => bail!("windows_installer must be \"zip\", \"nsis\" or \"both\""),
    };
    Ok(Config {
        targets,
        console,
        static_crt,
        icon,
        company,
        description,
        sign,
        zip,
        installer,
    })
}

fn resolve_icon(game: &GameInfo, raw: &str) -> Result<PathBuf> {
    let rel = Path::new(raw);
    let ok = !raw.trim().is_empty()
        && rel
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    ensure!(
        ok,
        "windows_icon {raw:?} must be a relative path without '..'"
    );
    [game.dir.join(rel), game.root.join(rel)]
        .into_iter()
        .find(|p| p.is_file())
        .with_context(|| format!("windows_icon {raw:?} not found"))
}

fn parse_targets(game: &GameInfo) -> Result<Vec<(&'static str, &'static str)>> {
    let Some(val) = game.setting("windows_targets") else {
        return Ok(vec![TARGETS[0]]);
    };
    let arr = val.as_array().context("windows_targets must be an array")?;
    ensure!(!arr.is_empty(), "windows_targets must not be empty");
    let (mut out, mut seen) = (Vec::with_capacity(arr.len()), BTreeSet::new());
    for item in arr {
        let name = item.as_str().context("windows_targets must be strings")?;
        let pair = TARGETS
            .iter()
            .copied()
            .find(|(t, _)| *t == name)
            .with_context(|| format!("unsupported {name:?} in windows_targets"))?;
        ensure!(seen.insert(pair.0), "duplicate {name:?} in windows_targets");
        out.push(pair);
    }
    Ok(out)
}

fn load_videos(game: &GameInfo) -> Result<Vec<(String, Vec<u8>)>> {
    let root = game.dir.join("videos");
    devtools::assets::video_files_in(&game.dir)?
        .into_iter()
        .map(|p| {
            let rel = p
                .strip_prefix(&root)
                .with_context(|| format!("{} outside videos/", p.display()))?;
            let bytes = fs::read(&p).with_context(|| format!("reading {}", p.display()))?;
            Ok((rel.to_string_lossy().replace('\\', "/"), bytes))
        })
        .collect()
}

impl Builder for Windows {
    fn platform(&self) -> &str {
        "windows"
    }

    fn needs(&self, game: &GameInfo, release: &Release) -> Vec<Need> {
        match parse_config(game) {
            Ok(cfg) => {
                let mut needs = self.tools.needs(game, &cfg.targets);
                if cfg.installer {
                    needs.extend(installer::need(self));
                }
                if cfg.sign && release.signed {
                    needs.extend(signer::needs(game, self));
                }
                needs
            }
            Err(e) => vec![Need::new(
                e.to_string(),
                "Correct it in the game's manifest.",
            )],
        }
    }

    fn prepare(&self, game: &GameInfo, _: &Release) -> Result<()> {
        if parse_config(game)?.sign {
            signing::prepare(game)?;
        }
        Ok(())
    }

    fn build(&self, game: &GameInfo, release: &Release, out: &Path) -> Result<Vec<Artifact>> {
        let (cfg, videos) = (parse_config(game)?, load_videos(game)?);
        let (ver, bld, name) = (&release.version, release.build, game.name());
        let (mode, sign) = match (cfg.sign, release.signed) {
            (false, _) => (Signing::NotNeeded, None),
            (true, false) => (Signing::Unsigned, None),
            (true, true) => (Signing::Signed, Some(SigningConfig::load(game, self)?)),
        };
        let res_spec = ResourceSpec {
            package: &game.package,
            product_name: &game.display_name,
            description: &cfg.description,
            company: &cfg.company,
            version: ver,
            build: bld,
            icon_path: cfg.icon.as_deref(),
        };
        let mut artifacts = Vec::with_capacity(cfg.targets.len());
        let triples: Vec<&str> = cfg.targets.iter().map(|&(triple, _)| triple).collect();
        let model_stage = ModelStage {
            root: &game.root,
            package: &game.package,
            dir: &game.dir,
            profile: L3d2Profile::DesktopBc,
            targets: &triples,
            env: &process_env,
        }
        .write()?;
        for &(target, arch) in &cfg.targets {
            let rel = PathBuf::from(format!(
                "target/linterna-windows-res/{}-{target}.res",
                game.package
            ));
            let abs = game.root.join(&rel);
            write_res(&abs, &res_spec)?;
            let link = if abs.to_string_lossy().contains(char::is_whitespace) {
                &rel
            } else {
                &abs
            };
            let mut exe = self.tools.build_exe(
                game,
                target,
                (cfg.console, cfg.static_crt),
                Some(link),
                model_stage.as_deref(),
            )?;
            let stem = format!("{name}-{ver}-{bld}-windows-{arch}");
            // Made after the build, so that a password is not in a file for longer than it takes to sign.
            let signer = sign.as_ref().map(|s| Signer::new(self, s)).transpose()?;
            if let Some(signer) = &signer {
                let signed = game.root.join("target/linterna-windows-sign");
                fs::create_dir_all(&signed)?;
                let signed = signed.join(format!("{stem}.exe"));
                signer.sign(&exe, &signed)?;
                exe = signed;
            }
            let exe_bytes = fs::read(&exe).with_context(|| format!("reading {}", exe.display()))?;
            let meta = serde_json::json!({"version": ver, "build": bld, "target": target});
            let mk = |p, bytes| ZipEntry {
                path: format!("{stem}/{p}"),
                bytes,
            };
            let mut entries = vec![
                mk(format!("{}.exe", game.package), exe_bytes),
                mk("version.json".into(), format!("{meta}\n").into_bytes()),
            ];
            for (rel, bytes) in &videos {
                entries.push(mk(format!("videos/{rel}"), bytes.clone()));
            }
            if cfg.zip {
                let filename = format!("{stem}.zip");
                write_zip(&out.join(&filename), &entries)?;
                artifacts.push(Artifact::new(filename, "zip", mode));
            }
            if cfg.installer {
                let (filename, of) = (format!("{stem}-setup.exe"), (self, game, &cfg));
                let dest = out.join(&filename);
                installer::build(of, (ver, &stem), &entries, signer.as_ref(), &dest)?;
                artifacts.push(Artifact::new(filename, "exe", mode));
            }
        }
        Ok(artifacts)
    }
}
