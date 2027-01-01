use crate::body_rules::RulesView3d;
use crate::cloth_rules::{CLOTH_TAG, ClothRules3d};
use crate::clusters::{CLUSTER_TAG, ClusteredPart3d, enc_clusters};
use crate::joint_rules::{JOINT_RULES_TAG, JointRules3d};
use crate::l3d::{Enc, enc_mat};
use crate::l3d_dec::Dec;
use crate::l3d2::{L3dView, write_l3d2_container};
use crate::l3d2_meta::{L3d2Meta, ensure, validate_meta};
use crate::l3d2_sim::{L3dSimBundle, encode_sim0};
use crate::pages::{PAGE_LIST_TAG, PAGES_TAG, PagedPart3d, enc_pages};
use crate::subsurface::{SUBSURFACE_TAG, Subsurface3d};
use crate::{
    Asset3dError, Asset3dError::InvalidL3d, ChunkCodec, L3d2ChunkSpec, L3d2Header, L3d2Profile,
    SkinBindAsset3d,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SparseMorphDelta {
    pub vertex_index: u32,
    pub dpos: [i16; 3],
    pub dnrm: Option<[i16; 3]>,
    pub dtan: Option<[i16; 3]>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SparseMorphTarget {
    pub name: String,
    pub pos_scale: [u32; 3],
    pub nrm_scale: [u32; 3],
    pub tan_scale: [u32; 3],
    pub entries: Vec<SparseMorphDelta>,
}
#[derive(Clone, Debug)]
pub struct L3d2CookedInput {
    pub profile: L3d2Profile,
    pub render_fingerprint: [u8; 32],
    pub sim: L3dSimBundle,
    pub meta: L3d2Meta,
    pub vertex_bytes: Vec<u8>,
    pub index_bytes: Vec<u8>,
    pub morphs: Vec<Vec<SparseMorphTarget>>,
    pub tex_bytes: Vec<u8>,
    pub debug_edges: Option<Vec<u8>>,
    pub geometry_codec: ChunkCodec,
    pub tex_codec: ChunkCodec,
}

fn dec_i16x3(d: &mut Dec<'_>) -> Result<[i16; 3], Asset3dError> {
    let b = d.arr::<6>()?;
    Ok([0, 2, 4].map(|i| i16::from_le_bytes([b[i], b[i + 1]])))
}
pub(crate) fn validate_skins(m: &L3d2Meta, skins: &[SkinBindAsset3d]) -> Result<(), Asset3dError> {
    for s in &m.submeshes {
        if let Some(si) = s.skin {
            let sk = skins.get(usize::from(si)).ok_or(InvalidL3d("skin"))?;
            let ok = s
                .bone_palette
                .iter()
                .all(|&b| usize::from(b) < sk.joints.len());
            ensure(ok, "bone palette")?;
        }
    }
    Ok(())
}
fn validate_morphs(meta: &L3d2Meta, all: &[Vec<SparseMorphTarget>]) -> Result<(), Asset3dError> {
    ensure(all.len() == meta.submeshes.len(), "morph submesh count")?;
    for (s, targets) in meta.submeshes.iter().zip(all) {
        ensure(targets.len() == s.morph_names.len(), "morph target count")?;
        for (t, name) in targets.iter().zip(&s.morph_names) {
            ensure(t.name == *name, "morph name")?;
            let (hn, ht, mut prev) = (t.nrm_scale != [0; 3], t.tan_scale != [0; 3], None);
            for d in &t.entries {
                ensure(d.vertex_index < s.vertex_count, "morph vertex index")?;
                ensure(prev.is_none_or(|p| d.vertex_index > p), "morph order")?;
                ensure(
                    d.dnrm.is_some() == hn && d.dtan.is_some() == ht,
                    "morph flags",
                )?;
                prev = Some(d.vertex_index);
            }
        }
    }
    Ok(())
}
fn enc_meta(m: &L3d2Meta) -> Vec<u8> {
    let mut e = Enc(Vec::with_capacity(256));
    e.vec(&m.submeshes, |e, s| {
        e.str(&s.name);
        e.opt(s.part_order, Enc::u32);
        e.u8(s.group);
        e.opt(s.material, Enc::u16);
        e.opt(s.skin, Enc::u16);
        e.vec(&s.bone_palette, |e, &b| e.u16(b));
        e.u8(s.vertex_format as u8);
        [s.vertex_offset, s.vertex_count]
            .into_iter()
            .for_each(|w| e.u32(w));
        e.u8(s.index_width as u8);
        e.u32(s.index_byte_offset);
        e.vec(&s.lods, |e, l| {
            [l.index_offset, l.index_count]
                .into_iter()
                .for_each(|w| e.u32(w));
            e.u16(l.max_screen_error_px);
            e.fx(l.min_distance_fx);
        });
        e.vec(&s.morph_names, |e, n| e.str(n));
        e.vec(&s.default_morph_weights, |e, &w| e.fx(w));
    });
    e.vec(&m.materials, |e, mm| {
        enc_mat(e, &mm.mat);
        e.0.extend([u8::from(mm.normal_is_rg), u8::from(mm.mr_is_rg)]);
    });
    e.vec(&m.textures, |e, t| {
        [t.width, t.height].into_iter().for_each(|w| e.u16(w));
        e.0.extend([t.format as u8, t.mip_kind as u8]);
        e.vec(&t.mips, |e, p| {
            [p.byte_offset, p.byte_len]
                .into_iter()
                .for_each(|w| e.u32(w));
            [p.width, p.height].into_iter().for_each(|w| e.u16(w));
        });
    });
    e.0
}
fn enc_mrph(all: &[Vec<SparseMorphTarget>]) -> Vec<u8> {
    let mut e = Enc(Vec::with_capacity(128));
    let w3 = |e: &mut Enc, v: [i16; 3]| {
        for x in v {
            e.0.extend(x.to_le_bytes());
        }
    };
    e.vec(all, |e, targets| {
        e.vec(targets, |e, t| {
            for word in t
                .pos_scale
                .into_iter()
                .chain(t.nrm_scale)
                .chain(t.tan_scale)
            {
                e.u32(word);
            }
            e.vec(&t.entries, |e, d| {
                e.u32(d.vertex_index);
                w3(e, d.dpos);
                if let Some(n) = d.dnrm {
                    w3(e, n);
                }
                if let Some(tn) = d.dtan {
                    w3(e, tn);
                }
            });
        });
    });
    e.0
}
pub fn encode_l3d2(i: &L3d2CookedInput) -> Result<Vec<u8>, Asset3dError> {
    encode_l3d2_with_clusters(i, &[])
}

/// As [`encode_l3d2`], with the clusters of some of the parts. Each comes with the number of its part, in rising order.
pub fn encode_l3d2_with_clusters(
    i: &L3d2CookedInput,
    clusters: &[(u32, ClusteredPart3d)],
) -> Result<Vec<u8>, Asset3dError> {
    encode_l3d2_with_rules(i, clusters, None, &JointRules3d::default())
}

/// As [`encode_l3d2`], with pages for some of the parts, of which the vertices and indices are the coarse mesh. Each comes
/// with the number of its part, in rising order. `bytes` are those of all pages.
pub fn encode_l3d2_with_pages(
    i: &L3d2CookedInput,
    parts: &[(u32, PagedPart3d)],
    bytes: &[u8],
) -> Result<Vec<u8>, Asset3dError> {
    let pages = (!parts.is_empty()).then_some((parts, bytes));
    encode_l3d2_with_rules(i, &[], pages, &JointRules3d::default())
}

/// The parts that have pages, and the bytes of all pages.
pub type Pages<'a> = (&'a [(u32, PagedPart3d)], &'a [u8]);

/// As [`encode_l3d2`], with clusters or pages for some of the parts, and the rules of the first skin's joints: a
/// `&JointRules3d` or a `&BodyRules3d`.
pub fn encode_l3d2_with_rules<'a>(
    i: &L3d2CookedInput,
    clusters: &[(u32, ClusteredPart3d)],
    pages: Option<Pages<'_>>,
    rules: impl Into<RulesView3d<'a>>,
) -> Result<Vec<u8>, Asset3dError> {
    encode_l3d2_with_cloth(i, clusters, pages, rules, &ClothRules3d::default())
}

/// As [`encode_l3d2_with_rules`], with the cloth of the first skin.
pub fn encode_l3d2_with_cloth<'a>(
    i: &L3d2CookedInput,
    clusters: &[(u32, ClusteredPart3d)],
    pages: Option<Pages<'_>>,
    rules: impl Into<RulesView3d<'a>>,
    cloth: &ClothRules3d,
) -> Result<Vec<u8>, Asset3dError> {
    encode_l3d2_with_subsurface(i, clusters, pages, rules, cloth, &[])
}

/// As [`encode_l3d2_with_cloth`], with the materials that light goes into.
pub fn encode_l3d2_with_subsurface<'a>(
    i: &L3d2CookedInput,
    clusters: &[(u32, ClusteredPart3d)],
    pages: Option<Pages<'_>>,
    rules: impl Into<RulesView3d<'a>>,
    cloth: &ClothRules3d,
    subsurface: &[Subsurface3d],
) -> Result<Vec<u8>, Asset3dError> {
    let rules = rules.into();
    let (vl, il, tl) = (i.vertex_bytes.len(), i.index_bytes.len(), i.tex_bytes.len());
    validate_meta(&i.meta, vl, il, tl)?;
    validate_skins(&i.meta, &i.sim.skins)?;
    let mrph = if i.meta.submeshes.iter().any(|s| !s.morph_names.is_empty()) {
        validate_morphs(&i.meta, &i.morphs)?;
        Some(enc_mrph(&i.morphs))
    } else {
        let empty = i.morphs.is_empty()
            || (i.morphs.len() == i.meta.submeshes.len() && i.morphs.iter().all(Vec::is_empty));
        ensure(empty, "morph count")?;
        None
    };
    let clus = (!clusters.is_empty())
        .then(|| enc_clusters(&i.meta, clusters))
        .transpose()?;
    let list = pages
        .map(|(parts, bytes)| enc_pages(&i.meta, parts, bytes.len()))
        .transpose()?;
    let joints = i.sim.skins.first().map(|s| s.joints.len());
    let rules = (!rules.is_empty()).then(|| {
        ensure(
            joints == Some(rules.joints.joints as usize),
            "joint rule skin",
        )?;
        rules.encode()
    });
    let rules = rules.transpose()?;
    let cloth = (!cloth.is_empty()).then(|| {
        ensure(joints == Some(cloth.joints as usize), "cloth skin")?;
        cloth.encode()
    });
    let cloth = cloth.transpose()?;
    let subsurface = subsurface.last().map(|last| {
        let there = usize::from(last.material) < i.meta.materials.len();
        ensure(there, "subsurface material")?;
        Subsurface3d::encode(subsurface)
    });
    let subsurface = subsurface.transpose()?;
    let (sim, meta, gc) = (encode_sim0(&i.sim), enc_meta(&i.meta), i.geometry_codec);
    let spec = |tag, codec, raw| L3d2ChunkSpec {
        tag,
        codec,
        align_log2: 4,
        flags: 0,
        raw,
    };
    let mut chunks = vec![
        spec(*b"SIM0", ChunkCodec::Raw, &sim),
        spec(*b"META", ChunkCodec::Raw, &meta),
        spec(*b"VERT", gc, &i.vertex_bytes),
        spec(*b"INDX", gc, &i.index_bytes),
    ];
    chunks.extend(mrph.as_deref().map(|m| spec(*b"MRPH", gc, m)));
    chunks.push(spec(*b"TEXD", i.tex_codec, &i.tex_bytes));
    chunks.extend(clus.as_deref().map(|c| spec(CLUSTER_TAG, gc, c)));
    if let (Some(list), Some((_, bytes))) = (&list, pages) {
        chunks.push(spec(PAGE_LIST_TAG, gc, list));
        chunks.push(spec(PAGES_TAG, ChunkCodec::Raw, bytes));
    }
    let rules = rules.as_deref();
    chunks.extend(rules.map(|r| spec(JOINT_RULES_TAG, ChunkCodec::Raw, r)));
    let cloth = cloth.as_deref();
    chunks.extend(cloth.map(|c| spec(CLOTH_TAG, ChunkCodec::Raw, c)));
    let subsurface = subsurface.as_deref();
    chunks.extend(subsurface.map(|s| spec(SUBSURFACE_TAG, ChunkCodec::Raw, s)));
    chunks.extend(i.debug_edges.as_deref().map(|e| spec(*b"EDGE", gc, e)));
    let h = L3d2Header {
        header_flags: u16::from(i.debug_edges.is_some()),
        profile: i.profile,
        sim_fingerprint: i.sim.sim_fingerprint,
        render_fingerprint: i.render_fingerprint,
        ..L3d2Header::default()
    };
    write_l3d2_container(&h, &chunks)
}
impl<'a> L3dView<'a> {
    pub fn decode_morphs(&self) -> Result<Vec<Vec<SparseMorphTarget>>, Asset3dError> {
        let meta = self.meta()?;
        if self.chunk_entry(*b"MRPH").is_none() {
            let none = meta.submeshes.iter().all(|s| s.morph_names.is_empty());
            ensure(none, "missing mrph")?;
            return Ok(Vec::new());
        }
        let raw = self.chunk_bytes(*b"MRPH")?;
        let mut d = Dec(&raw);
        let u3 = |d: &mut Dec<'_>| Ok::<_, Asset3dError>([d.u32()?, d.u32()?, d.u32()?]);
        let sub_count = d.u32()? as usize;
        ensure(sub_count == meta.submeshes.len(), "morph submesh count")?;
        let mut out = Vec::with_capacity(sub_count);
        for sm in &meta.submeshes {
            let tc = d.u32()? as usize;
            ensure(tc == sm.morph_names.len(), "morph target count")?;
            let mut targets = Vec::with_capacity(tc);
            for name in &sm.morph_names {
                let (pos_scale, nrm_scale, tan_scale) = (u3(&mut d)?, u3(&mut d)?, u3(&mut d)?);
                let (hn, ht) = (nrm_scale != [0; 3], tan_scale != [0; 3]);
                let min_e = 10 + 6 * usize::from(hn) + 6 * usize::from(ht);
                let entries = d.vec(min_e, |d| {
                    Ok(SparseMorphDelta {
                        vertex_index: d.u32()?,
                        dpos: dec_i16x3(d)?,
                        dnrm: hn.then(|| dec_i16x3(d)).transpose()?,
                        dtan: ht.then(|| dec_i16x3(d)).transpose()?,
                    })
                })?;
                targets.push(SparseMorphTarget {
                    name: name.clone(),
                    pos_scale,
                    nrm_scale,
                    tan_scale,
                    entries,
                });
            }
            out.push(targets);
        }
        ensure(d.0.is_empty(), "trailing")?;
        validate_morphs(&meta, &out)?;
        Ok(out)
    }
}
