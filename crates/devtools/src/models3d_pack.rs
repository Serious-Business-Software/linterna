use crate::assets::{is_generated, valid_name};
use crate::models3d::prepare_model_for_pack;
use crate::models3d_cook::{ModelPackOptions, cook_model_to_l3d2};
use crate::skel_assets::MAX_SOURCE;
use anyhow::{Context, Result, bail, ensure};
use assets3d::animation::RawEvent3d;
use assets3d::l3d2_types::L3d2Profile;
use assets3d::model::ModelAsset3d;
use fixed::decimal_scaled;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum ModelSpec {
    Path(String),
    Detailed(DetailedModelSpec),
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum LodSpec {
    Enabled(bool),
    Ratios(Vec<f32>),
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DetailedModelSpec {
    pub path: String,
    #[serde(default)]
    pub events: BTreeMap<String, Vec<ModelEventSpec>>,
    #[serde(default)]
    pub strict_extensions: bool,
    #[serde(default)]
    pub ignore: Vec<String>,
    #[serde(default)]
    pub max_texture_size: Option<u32>,
    #[serde(default)]
    pub lods: Option<LodSpec>,
    #[serde(default)]
    pub keep_edges: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelEventSpec {
    pub time: String,
    pub name: String,
}

impl ModelSpec {
    pub fn path(&self) -> &str {
        match self {
            Self::Path(p) => p,
            Self::Detailed(d) => &d.path,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct PackedModel {
    pub name: String,
    pub l3d: Vec<u8>,
    pub warnings: Vec<String>,
}

pub fn check_models(models: &BTreeMap<String, ModelSpec>) -> Result<()> {
    for (name, spec) in models {
        ensure!(
            valid_name(name) && name != "models",
            "model name {name:?} must be a lowercase identifier other than \"models\""
        );
        let p = spec.path();
        ensure!(
            !p.is_empty()
                && Path::new(p)
                    .components()
                    .all(|c| matches!(c, Component::Normal(_))),
            "model {name}: {p:?} must be a relative path inside the game crate"
        );
        ensure!(p.ends_with(".glb"), "model {name}: {p:?} must end in .glb");
        if let ModelSpec::Detailed(d) = spec {
            ensure!(
                d.max_texture_size != Some(0),
                "model {name}: max_texture_size must be > 0"
            );
            if let Some(LodSpec::Ratios(rs)) = &d.lods {
                ensure!(
                    !rs.is_empty() && rs.iter().all(|&r| r.is_finite() && r > 0.0 && r <= 1.0),
                    "model {name}: lods ratios must be finite values in (0, 1]"
                );
            }
        }
    }
    Ok(())
}

pub fn model_path(dir: &Path, name: &str) -> PathBuf {
    dir.join("packed/models").join(format!("{name}.l3d"))
}

pub fn pack_models(dir: &Path, models: &BTreeMap<String, ModelSpec>) -> Result<Vec<PackedModel>> {
    let mut out = Vec::with_capacity(models.len());
    for (name, spec) in models {
        let src = dir.join(spec.path());
        let meta =
            std::fs::metadata(&src).with_context(|| format!("model {name}: {}", src.display()))?;
        ensure!(
            meta.len() <= MAX_SOURCE,
            "model {name}: {} exceeds {MAX_SOURCE} bytes",
            src.display()
        );
        let bytes =
            std::fs::read(&src).with_context(|| format!("model {name}: {}", src.display()))?;
        let (strict, events, ignore, pack_opts) = match spec {
            ModelSpec::Path(_) => (false, None, &[][..], ModelPackOptions::default()),
            ModelSpec::Detailed(d) => (
                d.strict_extensions,
                Some(&d.events),
                d.ignore.as_slice(),
                ModelPackOptions {
                    profile: L3d2Profile::Portable,
                    max_texture_size: d.max_texture_size,
                    lod_ratios: match &d.lods {
                        Some(LodSpec::Ratios(rs)) => Some(rs.clone()),
                        _ => None,
                    },
                    keep_edges: d.keep_edges,
                },
            ),
        };
        let (mut model, diag) = ModelAsset3d::from_glb_bytes_with_options(&bytes, strict)
            .with_context(|| format!("model {name}: {}", spec.path()))?;
        let mut warnings = Vec::new();
        for ext in diag.degraded_extensions {
            if !ignore.contains(&ext) {
                warnings.push(format!("model {name}: degraded extension {ext}"));
            }
        }
        for ch in diag.skipped_channels {
            if !ignore.contains(&ch) {
                warnings.push(format!("model {name}: skipped {ch}"));
            }
        }
        if let Some(ev_map) = events {
            let clip_names: Vec<String> = model.clips.iter().map(|c| c.name.clone()).collect();
            let avail = if clip_names.is_empty() {
                "<none>".to_owned()
            } else {
                clip_names.join(", ")
            };
            for (clip_name, evs) in ev_map {
                let Some(clip) = model.clips.iter_mut().find(|c| c.name == *clip_name) else {
                    bail!("model {name}: unknown clip {clip_name:?} (available clips: {avail})");
                };
                for ev in evs {
                    ensure!(
                        !ev.name.is_empty(),
                        "model {name}: empty event name in clip {clip_name:?}"
                    );
                    let scaled = decimal_scaled(&ev.time, 1_000_000).with_context(|| {
                        format!("model {name}: clip {clip_name} event time {:?}", ev.time)
                    })?;
                    ensure!(
                        scaled >= 0 && (scaled as u64) <= clip.duration_us,
                        "model {name}: event {:?} at {:?} ({scaled} us) is outside clip {clip_name:?} duration {} us (available clips: {avail})",
                        ev.name,
                        ev.time,
                        clip.duration_us
                    );
                    clip.events.push(RawEvent3d {
                        time_us: scaled as u64,
                        name: ev.name.clone(),
                    });
                }
                clip.events
                    .sort_by(|a, b| a.time_us.cmp(&b.time_us).then_with(|| a.name.cmp(&b.name)));
            }
        }
        prepare_model_for_pack(&mut model).with_context(|| format!("model {name}"))?;
        let l3d = cook_model_to_l3d2(&model, &pack_opts)
            .with_context(|| format!("model {name}: cook L3D2"))?;
        out.push(PackedModel {
            name: name.clone(),
            l3d,
            warnings,
        });
    }
    Ok(out)
}

pub fn models_table(models: &[PackedModel], engine: &str) -> Option<String> {
    if models.is_empty() {
        return None;
    }
    let d3 = if engine == "linterna::game" {
        "linterna::d3"
    } else {
        "game::d3"
    };
    let mut s = format!(
        "//! Generated by `cargo xtask assets` from `assets.json`. Do not edit: change the models or the manifest and\n\
         //! run the command again.\n\n\
         #[rustfmt::skip]\n\
         pub static MODELS: {d3}::ModelPack = {d3}::ModelPack {{\n    blobs: &[\n"
    );
    for m in models {
        s += &format!(
            "        include_bytes!(\"../packed/models/{}.l3d\"),\n",
            m.name
        );
    }
    s += "    ],\n};\n\n";
    for (i, m) in models.iter().enumerate() {
        let upper = m.name.to_uppercase();
        s += &format!(
            "#[rustfmt::skip]\npub const {upper}: {d3}::Mesh3dId = {d3}::Mesh3dId {{ pack: &MODELS, index: {i} }};\n"
        );
    }
    Some(s)
}

fn extra_models(dir: &Path, models: &[PackedModel]) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir.join("packed/models")) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.to_str().is_some_and(|s| s.ends_with(".l3d")))
        .filter(|p| !models.iter().any(|m| model_path(dir, &m.name) == *p))
        .collect();
    out.sort();
    out
}

pub fn write_models(dir: &Path, models: &[PackedModel], engine: &str) -> Result<()> {
    for m in models {
        let path = model_path(dir, &m.name);
        if std::fs::read(&path).ok().as_ref() != Some(&m.l3d) {
            std::fs::create_dir_all(dir.join("packed/models"))?;
            std::fs::write(path, &m.l3d)?;
        }
    }
    for extra in extra_models(dir, models) {
        std::fs::remove_file(extra)?;
    }
    let generated = dir.join("src/models.rs");
    match models_table(models, engine) {
        Some(text) if std::fs::read_to_string(&generated).ok() != Some(text.clone()) => {
            std::fs::write(&generated, text)?;
        }
        None if is_generated(&generated) => std::fs::remove_file(&generated)?,
        _ => {}
    }
    Ok(())
}

pub fn check_models_stale(dir: &Path, models: &[PackedModel], engine: &str) -> Vec<String> {
    let mut stale = Vec::new();
    for m in models {
        let path = model_path(dir, &m.name);
        if std::fs::read(&path).ok().as_ref() != Some(&m.l3d) {
            stale.push(path.display().to_string());
        }
    }
    for extra in extra_models(dir, models) {
        stale.push(extra.display().to_string());
    }
    let generated = dir.join("src/models.rs");
    let stale_table = match models_table(models, engine) {
        Some(text) => std::fs::read_to_string(&generated).ok() != Some(text),
        None => is_generated(&generated),
    };
    if stale_table {
        stale.push(generated.display().to_string());
    }
    stale
}
