//! The Windows builder: a game packaged as a portable `.zip` archive containing its MSVC
//! executable, `version.json`, and any `videos/` clips.
#![forbid(unsafe_code)]

pub mod archive;
pub mod tools;
pub use tools::Tools;

use crate::archive::{ZipEntry, write_zip};
use anyhow::{Context, Result, bail, ensure};
use builders::{Artifact, Builder, GameInfo, Need, Release, Signing};
use devtools::model_stage::{ModelStage, process_env};
use devtools::models3d_pack::L3d2Profile;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

const TARGETS: [(&str, &str); 2] = [
    ("x86_64-pc-windows-msvc", "x86_64"),
    ("aarch64-pc-windows-msvc", "aarch64"),
];

/// Builds a game as portable Windows MSVC `.zip` archives.
#[derive(Clone, Debug, Default)]
pub struct Windows {
    tools: Tools,
}

impl Windows {
    /// Returns a Windows builder configured with explicit [`Tools`].
    pub fn with_tools(tools: Tools) -> Windows {
        Windows { tools }
    }
}

type Config = (Vec<(&'static str, &'static str)>, bool, bool);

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
    Ok((targets, console, static_crt))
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

    fn needs(&self, game: &GameInfo, _: &Release) -> Vec<Need> {
        match parse_config(game) {
            Ok((targets, _, _)) => self.tools.needs(game, &targets),
            Err(e) => vec![Need::new(
                e.to_string(),
                "Correct it in the game's manifest.",
            )],
        }
    }

    fn prepare(&self, game: &GameInfo, _: &Release) -> Result<()> {
        parse_config(game).map(|_| ())
    }

    fn build(&self, game: &GameInfo, release: &Release, out: &Path) -> Result<Vec<Artifact>> {
        let ((targets, console, static_crt), videos) = (parse_config(game)?, load_videos(game)?);
        let (ver, bld, name) = (&release.version, release.build, game.name());
        let mut artifacts = Vec::with_capacity(targets.len());
        let triples: Vec<&str> = targets.iter().map(|&(triple, _)| triple).collect();
        let model_stage = ModelStage {
            root: &game.root,
            package: &game.package,
            dir: &game.dir,
            profile: L3d2Profile::DesktopBc,
            targets: &triples,
            env: &process_env,
        }
        .write()?;
        for (target, arch) in targets {
            let exe = self.tools.build_exe(
                game,
                target,
                (console, static_crt),
                model_stage.as_deref(),
            )?;
            let exe_bytes = fs::read(&exe).with_context(|| format!("reading {}", exe.display()))?;
            let stem = format!("{name}-{ver}-{bld}-windows-{arch}");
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
            let filename = format!("{stem}.zip");
            write_zip(&out.join(&filename), &entries)?;
            artifacts.push(Artifact::new(filename, "zip", Signing::NotNeeded));
        }
        Ok(artifacts)
    }
}
