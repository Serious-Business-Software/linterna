//! Offline `L3D2` model cooker: orchestrates bone pre-sort, keyframe pruning,
//! submesh optimization, portable texture mip cooking, and chunk assembly.

use crate::models3d_levels::{PartLevels, fit_levels};
use crate::models3d_lod::DEFAULT_LOD_RATIOS;
use crate::models3d_opt::optimize_submesh;
use crate::models3d_pages::into_pages;
use crate::models3d_sim_opt::{prune_linear_track, sort_cloth, sort_model_skins, sort_rules};
use crate::models3d_tex::cook_textures;
use assets3d::body_rules::RulesView3d;
use assets3d::cloth_rules::ClothRules3d;
use assets3d::joint_rules::JointRules3d;
use assets3d::l3d2_meta::{L3d2Meta, L3d2MipSlice, L3d2SubmeshMeta, L3d2TexDesc};
use assets3d::l3d2_morph::{L3d2CookedInput, encode_l3d2_with_subsurface};
use assets3d::l3d2_rows::encode_texture_rows;
use assets3d::l3d2_sim::{L3dSimBundle, encode_sim0};
use assets3d::l3d2_types::{ChunkCodec, IndexWidth, L3d2Profile, MAX_RAW_CHUNK_BYTES};
use assets3d::model::ModelAsset3d;
use assets3d::subsurface::Subsurface3d;
use assets3d::verts::SubmeshAsset3d;
use assets3d::wire::Asset3dError;
use game::d3::AlphaMode3d;
use miniz_oxide::deflate;
use std::collections::{BTreeMap, BTreeSet};

const DEFLATE_LEVEL: u8 = 6;

/// Options controlling offline `L3D2` packing.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelPackOptions {
    pub profile: L3d2Profile,
    pub max_texture_size: Option<u32>,
    pub lod_ratios: Option<Vec<f32>>,
    pub keep_edges: bool,
}

impl Default for ModelPackOptions {
    fn default() -> Self {
        Self {
            profile: L3d2Profile::Portable,
            max_texture_size: None,
            lod_ratios: None,
            keep_edges: false,
        }
    }
}

fn default_max_tex(profile: L3d2Profile) -> u32 {
    match profile {
        L3d2Profile::Portable | L3d2Profile::DesktopBc => 2048,
        L3d2Profile::MobileEtc2 => 1024,
    }
}

fn sha256_bytes(data: &[u8]) -> Result<[u8; 32], Asset3dError> {
    let hex = video::sha256(data);
    let bytes = hex.as_bytes();
    if bytes.len() != 64 {
        return Err(Asset3dError::InvalidL3d("sha256 digest length"));
    }
    let nib = |b: u8| match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err(Asset3dError::InvalidL3d("sha256 digest hex")),
    };
    let mut out = [0u8; 32];
    for (i, dst) in out.iter_mut().enumerate() {
        *dst = (nib(bytes[i * 2])? << 4) | nib(bytes[i * 2 + 1])?;
    }
    Ok(out)
}

fn validate_opts(opts: &ModelPackOptions) -> Result<u32, Asset3dError> {
    let max_tex = opts
        .max_texture_size
        .unwrap_or_else(|| default_max_tex(opts.profile));
    if max_tex == 0 {
        return Err(Asset3dError::InvalidL3d("max_texture_size must be > 0"));
    }
    if let Some(ratios) = &opts.lod_ratios
        && (ratios.is_empty()
            || ratios
                .iter()
                .any(|&r| !r.is_finite() || r <= 0.0 || r > 1.0))
    {
        return Err(Asset3dError::InvalidL3d("invalid lod_ratios"));
    }
    Ok(max_tex)
}

fn pick_codec(raw: &[u8], profile: L3d2Profile, is_tex: bool) -> ChunkCodec {
    if raw.is_empty() {
        return ChunkCodec::Raw;
    }
    let def_len = deflate::compress_to_vec(raw, DEFLATE_LEVEL).len();
    if is_tex || !matches!(profile, L3d2Profile::DesktopBc) {
        if def_len < raw.len() {
            ChunkCodec::Deflate
        } else {
            ChunkCodec::Raw
        }
    } else if def_len * 100 >= raw.len() * 75 {
        ChunkCodec::Raw
    } else {
        ChunkCodec::Deflate
    }
}

/// Keeps the full size of each texture and drops its smaller levels.
///
/// Uncompressed, those levels add a third to a photograph and can double the download of flat art. The renderer makes
/// them when it loads the model.
fn full_size_only(textures: &mut [L3d2TexDesc], tex_bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for t in textures {
        t.mips.truncate(1);
        for m in &mut t.mips {
            out.resize(out.len().next_multiple_of(4), 0);
            let start = m.byte_offset as usize;
            *m = L3d2MipSlice {
                byte_offset: out.len() as u32,
                ..*m
            };
            out.extend_from_slice(&tex_bytes[start..start + m.byte_len as usize]);
        }
    }
    out
}

/// The codec that stores uncompressed textures in the fewest bytes.
fn pick_texture_codec(
    textures: &[L3d2TexDesc],
    tex_bytes: &[u8],
) -> Result<ChunkCodec, Asset3dError> {
    let deflated = |bytes: &[u8]| deflate::compress_to_vec(bytes, DEFLATE_LEVEL).len();
    let rows = deflated(&encode_texture_rows(textures, tex_bytes)?);
    let sizes = [
        (tex_bytes.len(), ChunkCodec::Raw),
        (deflated(tex_bytes), ChunkCodec::Deflate),
        (rows, ChunkCodec::DeflateRows),
    ];
    let smallest = sizes.into_iter().min_by_key(|&(len, _)| len);
    Ok(smallest.map_or(ChunkCodec::Raw, |(_, codec)| codec))
}

fn render_fingerprint(
    model: &ModelAsset3d,
    opts: &ModelPackOptions,
    max_tex: u32,
    (more_detail, stream): (bool, bool),
    subsurface: &[Subsurface3d],
) -> Result<[u8; 32], Asset3dError> {
    let mut buf = Vec::with_capacity(64);
    buf.extend_from_slice(&model.fingerprint);
    buf.push(opts.profile as u8);
    buf.extend_from_slice(&max_tex.to_le_bytes());
    buf.push(u8::from(opts.keep_edges));
    match &opts.lod_ratios {
        None => buf.push(0),
        Some(rs) => {
            buf.push(1);
            buf.extend_from_slice(&(rs.len() as u32).to_le_bytes());
            for &r in rs {
                buf.extend_from_slice(&r.to_bits().to_le_bytes());
            }
        }
    }
    if more_detail {
        buf.push(2);
    }
    if stream {
        buf.push(3);
    }
    if !subsurface.is_empty() {
        buf.push(4);
        buf.extend(Subsurface3d::encode(subsurface)?);
    }
    sha256_bytes(&buf)
}

/// Cooks an unpacked [`ModelAsset3d`] into a deterministic `L3D2` byte blob.
///
/// `sim_fingerprint`, `sim_sha256`, and `SIM0` bytes depend only on simulation-relevant data
/// (never on `profile`, `max_texture_size`, `lod_ratios`, or `keep_edges`).
/// When `opts.keep_edges` is set, the `EDGE` chunk stores `submesh_count: u32` (LE) followed
/// for each submesh `0..submesh_count` by `edge_index_count: u32` (LE, `= 2 * unique_edges`)
/// and that many LE `u32` vertex indices.
pub fn cook_model_to_l3d2(
    model: &ModelAsset3d,
    opts: &ModelPackOptions,
) -> Result<Vec<u8>, Asset3dError> {
    Ok(cook_model_with_notes(model, opts)?.0)
}

/// As [`cook_model_to_l3d2`], with a message about each part that has less detail to choose from than its size deserves.
pub fn cook_model_with_notes(
    model: &ModelAsset3d,
    opts: &ModelPackOptions,
) -> Result<(Vec<u8>, Vec<String>), Asset3dError> {
    cook_model_with_rules(model, opts, false, &JointRules3d::default())
}

/// As [`cook_model_with_notes`], with the large parts in pages that are loaded when a camera needs them. `keep_edges` is
/// an error, because the edges would be those of a mesh that is not there as a whole.
pub fn cook_streamed_model(
    model: &ModelAsset3d,
    opts: &ModelPackOptions,
) -> Result<(Vec<u8>, Vec<String>), Asset3dError> {
    cook_model_with_rules(model, opts, true, &JointRules3d::default())
}

/// As [`cook_model_with_notes`], or [`cook_streamed_model`] for a `stream`, with the rules of the joints of the model's
/// first skin, a `&JointRules3d` or a `&BodyRules3d`. They count for the `sim_fingerprint`. Without any the bytes are those of the other functions.
pub fn cook_model_with_rules<'a>(
    model: &ModelAsset3d,
    opts: &ModelPackOptions,
    stream: bool,
    rules: impl Into<RulesView3d<'a>>,
) -> Result<(Vec<u8>, Vec<String>), Asset3dError> {
    cook_model_with_cloth(model, opts, stream, rules, &ClothRules3d::default())
}

/// As [`cook_model_with_rules`], with the cloth of the first skin, which counts for the `sim_fingerprint` too.
pub fn cook_model_with_cloth<'a>(
    model: &ModelAsset3d,
    opts: &ModelPackOptions,
    stream: bool,
    rules: impl Into<RulesView3d<'a>>,
    cloth: &ClothRules3d,
) -> Result<(Vec<u8>, Vec<String>), Asset3dError> {
    cook_model_with_subsurface(model, opts, stream, rules, cloth, &[])
}

/// As [`cook_model_with_cloth`], with the materials that light goes into. They count for the `render_fingerprint` only.
pub fn cook_model_with_subsurface<'a>(
    model: &ModelAsset3d,
    opts: &ModelPackOptions,
    stream: bool,
    rules: impl Into<RulesView3d<'a>>,
    cloth: &ClothRules3d,
    subsurface: &[Subsurface3d],
) -> Result<(Vec<u8>, Vec<String>), Asset3dError> {
    if stream && opts.keep_edges {
        return Err(Asset3dError::InvalidL3d("a streamed model with its edges"));
    }
    let max_tex = validate_opts(opts)?;
    let rules = sort_rules(model.skins.first(), rules)?;
    let cloth = sort_cloth(model.skins.first(), cloth)?;
    let (mut sim, mut skins, mut clips) =
        (model.sim.clone(), model.skins.clone(), model.clips.clone());
    let palettes = sort_model_skins(model, &mut sim, &mut skins, &mut clips)?;
    clips
        .iter_mut()
        .flat_map(|c| &mut c.tracks)
        .for_each(prune_linear_track);

    let (max_morphs, default_morph_weights) =
        model
            .submeshes
            .iter()
            .fold((0usize, Vec::new()), |(c, w), s| {
                if s.morph_targets.len() > c {
                    (s.morph_targets.len(), s.default_morph_weights.clone())
                } else {
                    (c, w)
                }
            });
    let morph_count = u16::try_from(max_morphs)
        .map_err(|_| Asset3dError::TooManyMorphTargets { count: max_morphs })?;
    let mut sim_bundle = L3dSimBundle {
        sim_fingerprint: [0u8; 32],
        sim,
        skins,
        clips,
        morph_count,
        default_morph_weights,
    };
    let mut sim_bytes = encode_sim0(&sim_bundle);
    if !rules.is_empty() {
        sim_bytes.extend(rules.encode()?);
    }
    if !cloth.is_empty() {
        sim_bytes.extend(cloth.encode()?);
    }
    sim_bundle.sim_fingerprint = sha256_bytes(&sim_bytes)?;

    let (mut submeshes, mut vertex_bytes, mut index_bytes, mut morphs) = (
        Vec::with_capacity(model.submeshes.len()),
        Vec::new(),
        Vec::new(),
        Vec::new(),
    );
    let mut edge_bytes = opts.keep_edges.then(|| {
        let mut eb = Vec::new();
        eb.extend_from_slice(&(model.submeshes.len() as u32).to_le_bytes());
        eb
    });
    let mut edges_set = BTreeSet::new();
    let material = |sm: &SubmeshAsset3d| model.materials.get(usize::from(sm.material?));
    let optimized: Vec<_> = model
        .submeshes
        .iter()
        .map(|sm| {
            let uses_uv1 = material(sm).is_some_and(|m| m.uv_transform.tex_coord == 1);
            optimize_submesh(sm, uses_uv1)
        })
        .collect();
    let levels = model.submeshes.iter().zip(&optimized).map(|(sm, opt)| {
        let see_through = material(sm).is_some_and(|m| m.alpha_mode == AlphaMode3d::Blend);
        let ratios = opts.lod_ratios.as_deref();
        (opt, PartLevels::new(opt, ratios, see_through))
    });
    let mut levels: Vec<_> = levels.collect();
    let (mut pages, mut page_bytes, mut notes) = (Vec::new(), Vec::new(), Vec::new());
    // The vertices of the coarse meshes, by part.
    let mut coarse = BTreeMap::new();
    if stream {
        for (i, (opt, levels)) in (0..).zip(&mut levels) {
            notes.extend(levels.stuck().map(|note| (i as usize, note)));
            if let Some(clusters) = levels.clusters.take() {
                let cut = into_pages(opt, &levels.indices, &clusters, &mut page_bytes)?;
                pages.push((i, cut.part));
                levels.lods[0].index_count = cut.indices.len() as u32;
                levels.indices = cut.indices;
                coarse.insert(i, cut.vertex_bytes);
            }
        }
    }
    notes.extend(fit_levels(&mut levels, MAX_RAW_CHUNK_BYTES));
    let whole = DEFAULT_LOD_RATIOS.len();
    let more = |l: &PartLevels| l.clusters.is_some() || l.lods.len() > whole;
    let more_detail = opts.lod_ratios.is_none() && levels.iter().any(|(_, l)| more(l));
    let notes = notes.into_iter().map(|(i, note)| {
        let name = &model.submeshes[i].name;
        format!("part {name:?} {note}")
    });
    let notes = notes.collect();
    let mut clusters = Vec::new();
    let parts = model.submeshes.iter().zip(palettes).zip(levels);
    for (i, ((sm, bone_palette), (opt, levels))) in (0..).zip(parts) {
        clusters.extend(levels.clusters.map(|c| (i, c)));
        while !vertex_bytes.len().is_multiple_of(16) {
            vertex_bytes.push(0);
        }
        let vertex_offset = vertex_bytes.len() as u32;
        let vertices = coarse.get(&i).unwrap_or(&opt.vertex_bytes);
        vertex_bytes.extend_from_slice(vertices);
        while !index_bytes.len().is_multiple_of(4) {
            index_bytes.push(0);
        }
        let index_byte_offset = index_bytes.len() as u32;
        match opt.index_width {
            IndexWidth::U16 => {
                index_bytes.extend(
                    levels
                        .indices
                        .iter()
                        .flat_map(|&i| (i as u16).to_le_bytes()),
                );
            }
            IndexWidth::U32 => {
                index_bytes.extend(levels.indices.iter().flat_map(|&i| i.to_le_bytes()));
            }
        }
        if let Some(eb) = edge_bytes.as_mut() {
            edges_set.clear();
            for t in opt.indices_u32.chunks_exact(3) {
                for [a, b] in [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]] {
                    edges_set.insert([a.min(b), a.max(b)]);
                }
            }
            let edge_index_count = (edges_set.len() as u32) * 2;
            eb.extend_from_slice(&edge_index_count.to_le_bytes());
            for &[a, b] in &edges_set {
                eb.extend_from_slice(&a.to_le_bytes());
                eb.extend_from_slice(&b.to_le_bytes());
            }
        }
        let morph_names = opt.morphs.iter().map(|m| m.name.clone()).collect();
        morphs.push(opt.morphs.clone());
        submeshes.push(L3d2SubmeshMeta {
            name: sm.name.clone(),
            part_order: sm.part_order,
            group: sm.group,
            material: sm.material,
            skin: sm.skin,
            bone_palette,
            vertex_format: opt.format,
            vertex_offset,
            vertex_count: (vertices.len() / opt.format.byte_stride()) as u32,
            index_width: opt.index_width,
            index_byte_offset,
            lods: levels.lods,
            morph_names,
            default_morph_weights: sm.default_morph_weights.clone(),
        });
    }

    let (materials, mut textures, mut tex_bytes) = cook_textures(model, opts.profile, max_tex);
    let geometry_codec = pick_codec(&vertex_bytes, opts.profile, false);
    let tex_codec = if opts.profile == L3d2Profile::Portable {
        tex_bytes = full_size_only(&mut textures, &tex_bytes);
        pick_texture_codec(&textures, &tex_bytes)?
    } else {
        pick_codec(&tex_bytes, opts.profile, true)
    };
    let input = L3d2CookedInput {
        profile: opts.profile,
        render_fingerprint: render_fingerprint(
            model,
            opts,
            max_tex,
            (more_detail, stream),
            subsurface,
        )?,
        sim: sim_bundle,
        meta: L3d2Meta {
            submeshes,
            materials,
            textures,
        },
        vertex_bytes,
        index_bytes,
        morphs,
        tex_bytes,
        debug_edges: edge_bytes,
        geometry_codec,
        tex_codec,
    };
    // A streamed model has pages in the place of clusters.
    let (clusters, pages) = match pages.is_empty() {
        true => (&clusters[..], None),
        false => (&[][..], Some((&pages[..], &page_bytes[..]))),
    };
    let bytes = encode_l3d2_with_subsurface(&input, clusters, pages, &rules, &cloth, subsurface)?;
    Ok((bytes, notes))
}
