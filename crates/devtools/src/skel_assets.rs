//! Skeletons in `assets.json` (skeletal animation contract, rule 29). Each entry names one source: a `.skel.json`
//! (`path`), a Spine JSON export (`spine`) or a DragonBones JSON export (`dragonbones`), with the folder its images
//! come from. At build time an export is imported to `.skel.json` and written as `src/skeletons/<name>.skel.json`,
//! beside the generated `sprites.rs`, and each image the skeleton names is packed into the game's atlas as
//! `<skeleton>/<image>`, read from `<images>/<image>.png`.

use crate::assets::{Rgba, read_png};
use crate::skel_import::spine;
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use skel::SkeletonData;
use skel::data::Attachment;
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

/// The largest source file read, in bytes (rule 32).
pub const MAX_SOURCE: u64 = 64 << 20;

/// One `"skeletons"` entry of `assets.json`.
#[derive(Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkeletonSpec {
    /// A `.skel.json` used as it is.
    pub path: Option<String>,
    /// A Spine JSON export (4.1 to 4.3).
    pub spine: Option<String>,
    /// A DragonBones JSON export (5.5).
    pub dragonbones: Option<String>,
    /// The folder of the skeleton's images, relative to the game crate.
    pub images: Option<String>,
    /// The factor applied to an export's lengths, as decimal text.
    pub scale: Option<String>,
    /// Unsupported features to drop with a warning rather than refuse (rule 31).
    #[serde(default)]
    pub ignore: Vec<String>,
}

/// A skeleton ready to write and pack.
#[derive(Debug, PartialEq, Eq)]
pub struct Built {
    pub name: String,
    /// The `.skel.json` text.
    pub json: String,
    /// Each image the skeleton names, sorted, with its pixels.
    pub images: Vec<(String, Rgba)>,
    /// What the importer dropped because `ignore` listed it.
    pub warnings: Vec<String>,
}

/// The file a skeleton's `.skel.json` is written to under the game crate `dir`.
pub fn json_path(dir: &Path, name: &str) -> PathBuf {
    dir.join("src/skeletons").join(format!("{name}.skel.json"))
}

/// Reads `spec`'s source under `dir`, imports it if it is an export, and reads the images it names.
pub fn build(dir: &Path, name: &str, spec: &SkeletonSpec) -> Result<Built> {
    let sources = [&spec.path, &spec.spine, &spec.dragonbones];
    ensure!(
        sources.iter().filter(|s| s.is_some()).count() == 1,
        "skeleton {name}: give exactly one of path, spine and dragonbones"
    );
    let (json, warnings) = if let Some(path) = &spec.path {
        ensure!(
            spec.scale.is_none() && spec.ignore.is_empty(),
            "skeleton {name}: scale and ignore apply only to an import"
        );
        (read_source(dir, path)?, Vec::new())
    } else if let Some(path) = &spec.spine {
        let text = read_source(dir, path)?;
        let scale = spec.scale.as_deref().unwrap_or("1");
        let imported = spine::import(&text, name, scale, &spec.ignore)
            .map_err(|e| anyhow::anyhow!("skeleton {name}: {path}: {e}"))?;
        (imported.json, imported.warnings)
    } else {
        bail!("skeleton {name}: DragonBones import is not available yet")
    };
    let data = SkeletonData::from_json(&json, &|_| true)
        .map_err(|e| anyhow::anyhow!("skeleton {name}: {e}"))?;
    let folder = spec.images.as_deref();
    let mut names = BTreeSet::new();
    for skin in &data.skins {
        for ((slot, attachment), a) in &skin.attachments {
            let (Attachment::Region { sprite, .. } | Attachment::Mesh { sprite, .. }) = a else {
                continue;
            };
            let what = format!(
                "skeleton {name}: skin {} slot {} attachment {attachment}",
                skin.name,
                data.slots[usize::from(*slot)].name
            );
            ensure!(
                safe_name(&sprite.name),
                "{what}: image name {:?} must be a relative path",
                sprite.name
            );
            let expected = folder.map_or("<no images folder>".to_string(), |i| {
                format!("{i}/{}.png", sprite.name)
            });
            ensure!(
                folder.is_some() && dir.join(&expected).is_file(),
                "{what} needs the image {expected}"
            );
            names.insert(sprite.name.clone());
        }
    }
    let mut out = Vec::new();
    for image in names {
        let path = dir
            .join(folder.unwrap_or_default())
            .join(format!("{image}.png"));
        out.push((image, read_png(&path)?));
    }
    Ok(Built {
        name: name.to_string(),
        json,
        images: out,
        warnings,
    })
}

/// An image name that stays inside the images folder: relative, with no `..`.
fn safe_name(image: &str) -> bool {
    !image.is_empty()
        && !image.contains('\\')
        && Path::new(image)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

fn read_source(dir: &Path, path: &str) -> Result<String> {
    let full = dir.join(path);
    let size = std::fs::metadata(&full)
        .with_context(|| format!("read {}", full.display()))?
        .len();
    ensure!(size <= MAX_SOURCE, "{}: larger than 64 MiB", full.display());
    std::fs::read_to_string(&full).with_context(|| format!("read {}", full.display()))
}
