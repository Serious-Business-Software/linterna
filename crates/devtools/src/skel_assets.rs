//! Skeletons in `assets.json` (skeletal animation contract, rule 29). Each entry names one source: a `.skel.json`
//! (`path`), a Spine JSON export (`spine`) or a DragonBones JSON export (`dragonbones`), with the folder its images
//! come from. At build time an export is imported to `.skel.json` and written as `src/skeletons/<name>.skel.json`,
//! beside the generated `sprites.rs`, and each image the skeleton names is packed into the game's atlas as
//! `<skeleton>/<image>`, read from `<images>/<image>.png`.

use crate::assets::{Rgba, read_png};
use crate::skel_import::{dragonbones, spine};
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
    } else if let Some(path) = &spec.dragonbones {
        let text = read_source(dir, path)?;
        let scale = spec.scale.as_deref().unwrap_or("1");
        // The export does not record image sizes, so each comes from the image file it names.
        let size = |image: &str| {
            let folder = dir.join(spec.images.as_deref()?);
            let png = safe_name(image).then(|| read_png(&folder.join(format!("{image}.png"))));
            png?.ok().map(|png| (png.w, png.h))
        };
        let imported = dragonbones::import(&text, name, scale, &spec.ignore, &size)
            .map_err(|e| anyhow::anyhow!("skeleton {name}: {path}: {e}"))?;
        (imported.json, imported.warnings)
    } else {
        bail!("skeleton {name}: give exactly one of path, spine and dragonbones")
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

/// The kinds of named item a skeleton gets constants for: the module name, the id type, the lookup method and the
/// names.
fn kinds(data: &SkeletonData) -> [(&'static str, &'static str, &'static str, Vec<&str>); 6] {
    [
        (
            "bone",
            "BoneId",
            "bone",
            data.bones.iter().map(|b| b.name.as_str()).collect(),
        ),
        (
            "slot",
            "SlotId",
            "slot",
            data.slots.iter().map(|s| s.name.as_str()).collect(),
        ),
        (
            "anim",
            "AnimId",
            "animation",
            data.animations.iter().map(|a| a.name.as_str()).collect(),
        ),
        (
            "skin",
            "SkinId",
            "skin",
            data.skins.iter().map(|s| s.name.as_str()).collect(),
        ),
        (
            "ik",
            "IkId",
            "ik_constraint",
            data.ik.iter().map(|k| k.name.as_str()).collect(),
        ),
        (
            "event",
            "EventId",
            "event",
            data.events.iter().map(|e| e.name.as_str()).collect(),
        ),
    ]
}

/// A Rust constant name for each of `names`: uppercase, other characters as `_`, a leading `_` before a digit,
/// and the item's index (then underscores) appended when two names would otherwise collide.
pub fn constant_names(names: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let mut c: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_uppercase()
                } else {
                    '_'
                }
            })
            .collect();
        if !c.starts_with(|c: char| c.is_ascii_alphabetic()) {
            c.insert(0, '_');
        }
        if c == "_" || out.contains(&c) {
            c = format!("{c}_{i}");
        }
        while out.contains(&c) {
            c.push('_');
        }
        out.push(c);
    }
    out
}

/// The generated `src/skeletons.rs`, or `None` for a game without skeletons. `engine` is the path of the drawing
/// types (`linterna::game` or `game`); the skeleton types come from the matching `skel` path.
pub fn skeleton_table(skeletons: &[Built], engine: &str) -> Result<Option<String>> {
    if skeletons.is_empty() {
        return Ok(None);
    }
    let skel = engine.replace("game", "skel");
    let mut s = format!(
        "//! Generated by `cargo xtask assets` from `assets.json`. Do not edit: change the skeletons or the manifest\n\
         //! and run the command again.\n\n\
         use {skel}::{{SkeletonData, SkeletonId}};\n\
         use std::sync::LazyLock;\n\n\
         /// Registers every skeleton of this game, so saves and replays can find them by name (rule 26).\n\
         pub fn register() {{\n"
    );
    for b in skeletons {
        s += &format!("    {skel}::register(*{});\n", b.name.to_uppercase());
    }
    s += "}\n\n/// Reads, binds and leaks one embedded skeleton.\n#[rustfmt::skip]\nfn load(name: &str, json: &str) -> SkeletonId {\n    \
          let image = |n: &str| super::sprites::ATLAS.sprite(&format!(\"{name}/{n}\"));\n    \
          let mut data = SkeletonData::from_json(json, &|n| image(n).is_some()).expect(\"checked by cargo xtask assets\");\n    \
          data.bind(&image).expect(\"checked by cargo xtask assets\");\n    \
          SkeletonId::leak(data)\n}\n";
    for b in skeletons {
        let data = SkeletonData::from_json(&b.json, &|_| true)
            .map_err(|e| anyhow::anyhow!("skeleton {}: {e}", b.name))?;
        let (name, upper) = (&b.name, b.name.to_uppercase());
        s += &format!(
            "\n/// The `{name}` skeleton.\n#[rustfmt::skip]\npub static {upper}: LazyLock<SkeletonId> =\n    \
             LazyLock::new(|| load(\"{name}\", include_str!(\"skeletons/{name}.skel.json\")));\n\n\
             /// The ids of `{name}`'s bones, slots, animations, skins, IK constraints and events.\n#[rustfmt::skip]\npub mod {name} {{\n"
        );
        for (module, ty, method, names) in kinds(&data) {
            if names.is_empty() {
                continue;
            }
            s += &format!("    pub mod {module} {{\n        use std::sync::LazyLock;\n\n");
            for (item, constant) in names.iter().zip(constant_names(&names)) {
                s += &format!(
                    "        pub static {constant}: LazyLock<{skel}::{ty}> =\n            \
                     LazyLock::new(|| super::super::{upper}.data().{method}({item:?}).expect(\"generated\"));\n"
                );
            }
            s += "    }\n";
        }
        s += "}\n";
    }
    Ok(Some(s))
}
