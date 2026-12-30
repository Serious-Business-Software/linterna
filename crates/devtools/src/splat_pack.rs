//! The `splats` of `assets.json`: scanned `.ply` files packed into `packed/splats/` and listed in `src/splats.rs`.

use crate::assets::{is_generated, valid_name};
use crate::models3d_pack::PackedModel;
use crate::splat_convert::{
    DEFAULT_SPLATS, MOST_SPLATS, SplatPlacing, SplatSettings, SplatUp, convert_placed,
};
use crate::splat_facings::facings;
use crate::splat_ply::{read_ply, read_shines};
use crate::splat_skin::hang;
use anyhow::{Context, Result, ensure};
use assets3d::{SplatExtras3d, SplatShine3d};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

/// The largest `.ply` file that is read: about four million splats with all their colours.
const MAX_SOURCE: u64 = 1 << 30;

/// A splat file by its path, or with settings.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum SplatSpec {
    Path(String),
    Detailed(DetailedSplatSpec),
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DetailedSplatSpec {
    pub path: String,
    /// The splats to keep, the largest and most solid first.
    #[serde(default = "default_splats")]
    pub max_splats: usize,
    /// How many units of the game one unit of the file is.
    #[serde(default = "default_scale")]
    pub scale: f64,
    /// The axis of the file that points up.
    #[serde(default)]
    pub up: SplatUp,
    /// Degrees to turn it by about the axis that points up, after `up` and `scale`.
    #[serde(default)]
    pub turn: f64,
    /// Units to move it by, after `turn`.
    #[serde(default, rename = "move")]
    pub shift: [f64; 3],
    /// Work out which way its splats face, for a cloud that the lights of a game fall on.
    #[serde(default)]
    pub lit: bool,
    /// Keep how rough its splats are and how much of a metal, which some files say, so that the lights shine in them.
    #[serde(default)]
    pub gloss: bool,
    /// The entry of `models` whose bones move it.
    pub skin: Option<String>,
}

fn default_splats() -> usize {
    DEFAULT_SPLATS
}

fn default_scale() -> f64 {
    1.0
}

impl SplatSpec {
    fn detailed(&self) -> Option<&DetailedSplatSpec> {
        match self {
            Self::Path(_) => None,
            Self::Detailed(d) => Some(d),
        }
    }

    fn placing(&self) -> SplatPlacing {
        let placing = |d: &DetailedSplatSpec| SplatPlacing {
            turn: d.turn,
            shift: d.shift,
        };
        self.detailed().map_or_else(SplatPlacing::default, placing)
    }

    fn skin(&self) -> Option<&str> {
        self.detailed()?.skin.as_deref()
    }
    fn path(&self) -> &str {
        match self {
            Self::Path(path) => path,
            Self::Detailed(d) => &d.path,
        }
    }

    fn settings(&self) -> SplatSettings {
        match *self {
            Self::Path(_) => SplatSettings::default(),
            Self::Detailed(ref d) => SplatSettings {
                max_splats: d.max_splats,
                scale: d.scale,
                up: d.up,
            },
        }
    }
}

/// A cloud ready to be written.
#[derive(Debug, PartialEq, Eq)]
pub struct PackedSplats {
    pub name: String,
    pub l3d: Vec<u8>,
    /// Two opposite corners of the box around it, in 1/65536 units.
    pub bounds: [[i32; 3]; 2],
    pub warnings: Vec<String>,
}

pub fn check_splats(splats: &BTreeMap<String, SplatSpec>) -> Result<()> {
    for (name, spec) in splats {
        ensure!(
            valid_name(name) && name != "splats",
            "splat name {name:?} must be a lowercase identifier other than \"splats\""
        );
        let path = spec.path();
        let inside = |c| matches!(c, Component::Normal(_));
        ensure!(
            !path.is_empty() && Path::new(path).components().all(inside),
            "splats {name}: {path:?} must be a relative path inside the game crate"
        );
        ensure!(
            path.ends_with(".ply"),
            "splats {name}: {path:?} must end in .ply"
        );
        let set = spec.settings();
        ensure!(
            (1..=MOST_SPLATS).contains(&set.max_splats),
            "splats {name}: max_splats must be from 1 to {MOST_SPLATS}"
        );
    }
    Ok(())
}

/// Packs the clouds. `models` are the packed models of the same game, whose bones can move them.
pub fn pack_splats(
    dir: &Path,
    splats: &BTreeMap<String, SplatSpec>,
    models: &[PackedModel],
) -> Result<Vec<PackedSplats>> {
    let pack = |(name, spec): (&String, &SplatSpec)| {
        let source = dir.join(spec.path());
        let size = std::fs::metadata(&source)?.len();
        ensure!(size <= MAX_SOURCE, "larger than {MAX_SOURCE} bytes");
        let bytes = std::fs::read(&source)?;
        let file = read_ply(&bytes)?;
        let mut made = convert_placed(&file, &spec.settings(), &spec.placing())?;
        let mut extras = SplatExtras3d::default();
        if spec.detailed().is_some_and(|d| d.lit) {
            extras.facings = facings(&made.cloud);
        }
        if spec.detailed().is_some_and(|d| d.gloss) {
            let (shines, notes) = read_shines(&bytes)?;
            let shine = |from: &Option<usize>| {
                let [rough, metal] = from.map_or([1.0, 0.0], |i| shines[i]);
                let [rough, metal] = [rough, metal].map(|v| (v * 255.0).round() as u8);
                SplatShine3d { rough, metal }
            };
            extras.shines = made.from.iter().map(shine).collect();
            made.warnings.extend(notes);
        }
        if let Some(skin) = spec.skin() {
            let model = models.iter().find(|m| m.name == skin);
            let model = model.with_context(|| format!("skin {skin:?} is not one of the models"))?;
            let hung = hang(&made.cloud, &model.l3d).with_context(|| format!("skin {skin:?}"))?;
            extras.skin = Some(hung.0);
            made.warnings.extend(hung.1);
        }
        let warnings = made.warnings.iter().map(|w| format!("splats {name}: {w}"));
        Ok(PackedSplats {
            name: name.clone(),
            l3d: made.cloud.encode_with(&extras)?,
            bounds: made.bounds,
            warnings: warnings.collect(),
        })
    };
    splats
        .iter()
        .map(|s| pack(s).with_context(|| format!("splats {}: {}", s.0, s.1.path())))
        .collect()
}

fn table(splats: &[PackedSplats], engine: &str) -> Option<String> {
    if splats.is_empty() {
        return None;
    }
    let d3 = if engine == "linterna::game" {
        "linterna::d3"
    } else {
        "game::d3"
    };
    let (mut files, mut boxes, mut names) = (String::new(), String::new(), String::new());
    for (i, s) in splats.iter().enumerate() {
        files += &format!(
            "        include_bytes!(\"../packed/splats/{}.l3d\"),\n",
            s.name
        );
        boxes += &format!("        {:?},\n", s.bounds);
        let name = s.name.to_uppercase();
        names += &format!(
            "#[rustfmt::skip]\npub const {name}: {d3}::SplatCloud3dId = {d3}::SplatCloud3dId {{ pack: &SPLATS, index: {i} }};\n"
        );
    }
    Some(format!(
        "//! Generated by `cargo xtask assets` from `assets.json`. Do not edit: change the splats or the manifest and\n\
         //! run the command again.\n\n\
         #[rustfmt::skip]\n\
         pub static SPLATS: {d3}::SplatPack = {d3}::SplatPack {{\n    blobs: &[\n{files}    ],\n    bounds: &[\n{boxes}    ],\n}};\n\n{names}"
    ))
}

/// What the game crate should hold: each file and its bytes. None means that there should be no such file.
fn wanted(dir: &Path, splats: &[PackedSplats], engine: &str) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    let folder = dir.join("packed/splats");
    let file = |s: &PackedSplats| folder.join(format!("{}.l3d", s.name));
    let mut out: Vec<_> = splats
        .iter()
        .map(|s| (file(s), Some(s.l3d.clone())))
        .collect();
    let mut old: Vec<PathBuf> = std::fs::read_dir(&folder)
        .map(|entries| entries.filter_map(|e| Some(e.ok()?.path())).collect())
        .unwrap_or_default();
    old.retain(|p| {
        p.extension().is_some_and(|e| e == "l3d") && !splats.iter().any(|s| file(s) == *p)
    });
    old.sort();
    out.extend(old.into_iter().map(|p| (p, None)));
    let source = dir.join("src/splats.rs");
    match table(splats, engine) {
        Some(text) => out.push((source, Some(text.into_bytes()))),
        // A file of that name that someone wrote by hand is theirs.
        None if is_generated(&source) => out.push((source, None)),
        None => {}
    }
    out.retain(|(path, bytes)| std::fs::read(path).ok() != *bytes);
    out
}

pub fn write_splats(dir: &Path, splats: &[PackedSplats], engine: &str) -> Result<()> {
    for (path, bytes) in wanted(dir, splats, engine) {
        let Some(bytes) = bytes else {
            std::fs::remove_file(path)?;
            continue;
        };
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::write(path, bytes)?;
    }
    Ok(())
}

/// The files that `cargo xtask assets` would change.
pub fn check_splats_stale(dir: &Path, splats: &[PackedSplats], engine: &str) -> Vec<String> {
    let stale = wanted(dir, splats, engine).into_iter();
    stale.map(|(path, _)| path.display().to_string()).collect()
}
