use crate::assets::{is_generated, valid_name};
use crate::models3d::prepare_model_for_pack;
use crate::models3d_cloth::try_cloth;
use crate::models3d_cook::{ModelPackOptions, cook_model_with_subsurface};
use crate::models3d_levels::CLUSTER_MIN_TRIS;
use crate::skel_assets::MAX_SOURCE;
use anyhow::{Context, Result, bail, ensure};
use assets3d::animation::RawEvent3d;
pub use assets3d::l3d2_types::L3d2Profile;
use assets3d::model::ModelAsset3d;
use assets3d::{BodyRules3d, ClothRules3d, L3dView, PAGES_TAG, Subsurface3d};
use clap::ValueEnum;
use fixed::decimal_scaled;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

/// Environment variable pointing staged release builds at profile-cooked `.l3d` files, in a folder for each crate.
pub const MODEL_STAGE_ENV: &str = "LINTERNA_MODEL_STAGE";
/// `rustc` flags enabling staged `include_bytes!` entries in generated `src/models.rs`.
pub const MODEL_STAGE_RUSTFLAGS: &str =
    "--cfg linterna_model_stage --check-cfg=cfg(linterna_model_stage)";

/// CLI-facing selector for the `L3D2` cook profile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum)]
pub enum ModelProfile {
    #[default]
    Portable,
    DesktopBc,
    MobileEtc2,
}

impl ModelProfile {
    pub const fn to_l3d2_profile(self) -> L3d2Profile {
        match self {
            Self::Portable => L3d2Profile::Portable,
            Self::DesktopBc => L3d2Profile::DesktopBc,
            Self::MobileEtc2 => L3d2Profile::MobileEtc2,
        }
    }
}

/// Appends [`MODEL_STAGE_RUSTFLAGS`] onto any existing `RUSTFLAGS` string.
pub fn model_stage_rustflags(existing: Option<&str>) -> String {
    match existing.map(str::trim).filter(|s| !s.is_empty()) {
        Some(prev) => format!("{prev} {MODEL_STAGE_RUSTFLAGS}"),
        None => MODEL_STAGE_RUSTFLAGS.to_owned(),
    }
}

/// Canonical staging directory under `target/` for a game's profile-cooked `.l3d` files, one folder per crate.
pub fn model_stage_root(workspace_root: &Path, crate_name: &str, profile: L3d2Profile) -> PathBuf {
    let slug = match profile {
        L3d2Profile::Portable => "portable",
        L3d2Profile::DesktopBc => "desktop-bc",
        L3d2Profile::MobileEtc2 => "mobile-etc2",
    };
    workspace_root
        .join("target/linterna-model-stage")
        .join(slug)
        .join(crate_name)
}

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
    /// Whether its large parts are loaded piece by piece, as a camera needs them.
    #[serde(default)]
    pub stream: bool,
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
            let whole = matches!(d.lods, None | Some(LodSpec::Enabled(true))) && !d.keep_edges;
            ensure!(
                !d.stream || whole,
                "model {name}: \"stream\" does not go with \"lods\" or \"keep_edges\""
            );
        }
    }
    Ok(())
}

pub fn model_path(dir: &Path, name: &str) -> PathBuf {
    dir.join("packed/models").join(format!("{name}.l3d"))
}

pub fn pack_models(dir: &Path, models: &BTreeMap<String, ModelSpec>) -> Result<Vec<PackedModel>> {
    pack_models_with_profile(dir, models, L3d2Profile::Portable)
}

pub fn pack_models_with_profile(
    dir: &Path,
    models: &BTreeMap<String, ModelSpec>,
    profile: L3d2Profile,
) -> Result<Vec<PackedModel>> {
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
            ModelSpec::Path(_) => (
                false,
                None,
                &[][..],
                ModelPackOptions {
                    profile,
                    ..ModelPackOptions::default()
                },
            ),
            ModelSpec::Detailed(d) => (
                d.strict_extensions,
                Some(&d.events),
                d.ignore.as_slice(),
                ModelPackOptions {
                    profile,
                    max_texture_size: d.max_texture_size,
                    lod_ratios: match &d.lods {
                        Some(LodSpec::Ratios(rs)) => Some(rs.clone()),
                        Some(LodSpec::Enabled(false)) => Some(vec![1.0]),
                        None | Some(LodSpec::Enabled(true)) => None,
                    },
                    keep_edges: d.keep_edges,
                },
            ),
        };
        let (mut model, diag, placements) = ModelAsset3d::from_glb_for_pack(&bytes, strict)
            .with_context(|| format!("model {name}: {}", spec.path()))?;
        let rules = BodyRules3d::from_glb(&bytes)
            .with_context(|| format!("model {name}: {}", spec.path()))?;
        let cloth = ClothRules3d::from_glb(&bytes)
            .with_context(|| format!("model {name}: {}", spec.path()))?;
        let subsurface = Subsurface3d::from_glb(&bytes)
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
        for (mesh, world) in model.submeshes.iter_mut().zip(placements) {
            crate::models3d::place_static(mesh, world);
        }
        prepare_model_for_pack(&mut model).with_context(|| format!("model {name}"))?;
        let stream = matches!(spec, ModelSpec::Detailed(d) if d.stream);
        let (l3d, notes) =
            cook_model_with_subsurface(&model, &pack_opts, stream, &rules, &cloth, &subsurface)
                .with_context(|| format!("model {name}: cook L3D2"))?;
        if stream && !L3dView::parse(&l3d).is_ok_and(|v| v.chunk_entry(PAGES_TAG).is_some()) {
            warnings.push(format!(
                "model {name}: \"stream\" changes nothing, because no part that keeps its shape and is not see-through has {CLUSTER_MIN_TRIS} triangles"
            ));
        }
        let cloth = try_cloth(&l3d).with_context(|| format!("model {name}: cloth"))?;
        let notes = notes.into_iter().chain(cloth);
        warnings.extend(notes.map(|n| format!("model {name}: {n}")));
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
         #[allow(unexpected_cfgs)]\n\
         #[rustfmt::skip]\n\
         pub static MODELS: {d3}::ModelPack = {d3}::ModelPack {{\n    blobs: &[\n"
    );
    for m in models {
        s += &format!(
            "        #[cfg(not(linterna_model_stage))]\n\
             \x20       include_bytes!(\"../packed/models/{name}.l3d\"),\n\
             \x20       #[cfg(linterna_model_stage)]\n\
             \x20       include_bytes!(concat!(env!(\"{MODEL_STAGE_ENV}\"), \"/\", env!(\"CARGO_PKG_NAME\"), \"/{name}.l3d\")),\n",
            name = m.name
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

/// Cooks `game_dir`'s 3D models into `stage_root` using `profile` without touching `packed/models/`.
/// Returns `Ok(None)` when the crate has no `assets.json` or no `models` entries.
pub fn stage_models_for_profile(
    game_dir: &Path,
    stage_root: &Path,
    profile: L3d2Profile,
) -> Result<Option<PathBuf>> {
    let manifest_path = game_dir.join("assets.json");
    if !manifest_path.is_file() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&manifest_path)
        .with_context(|| format!("read {}", manifest_path.display()))?;
    let manifest = crate::assets::read_manifest(&text)?;
    if manifest.models.is_empty() {
        return Ok(None);
    }
    let packed = pack_models_with_profile(game_dir, &manifest.models, profile)?;
    std::fs::create_dir_all(stage_root)
        .with_context(|| format!("create {}", stage_root.display()))?;
    let mut keep = Vec::with_capacity(packed.len());
    for m in &packed {
        let dest = stage_root.join(format!("{}.l3d", m.name));
        if std::fs::read(&dest).ok().as_ref() != Some(&m.l3d) {
            std::fs::write(&dest, &m.l3d).with_context(|| format!("write {}", dest.display()))?;
        }
        keep.push(dest);
    }
    for entry in
        std::fs::read_dir(stage_root).with_context(|| format!("read {}", stage_root.display()))?
    {
        let path = entry?.path();
        if path.is_file()
            && path.extension().and_then(|e| e.to_str()) == Some("l3d")
            && !keep.contains(&path)
        {
            std::fs::remove_file(&path).with_context(|| format!("remove {}", path.display()))?;
        }
    }
    let abs = std::path::absolute(stage_root)
        .with_context(|| format!("resolve {}", stage_root.display()))?;
    Ok(Some(abs))
}
