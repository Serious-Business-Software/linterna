//! Decodes a whole `L3D2` pack back into a [`ModelAsset3d`], for code that reads geometry or pictures.
//!
//! The renderer uploads packs without this, and [`L3dSimBundle::decode`] reads only what the simulation needs. Like the
//! rest of the crate it handles single-precision numbers as their IEEE 754 bits, in integer arithmetic.

use crate::l3d2::L3dView;
use crate::l3d2_meta::{L3d2Meta, L3d2SubmeshMeta, L3d2TexDesc, ensure};
use crate::l3d2_morph::{SparseMorphDelta, SparseMorphTarget, validate_skins};
use crate::l3d2_sim::L3dSimBundle;
use crate::tex_decode::decode_block_mip;
use crate::{
    Asset3dError, Asset3dError::InvalidL3d, DecodedTexture3d, IndexWidth, L3dVertexWords, MipKind,
    ModelAsset3d, MorphTargetAsset3d, SubmeshAsset3d, TexFormat, VertexFormatId,
};

const SIGN: u32 = 0x8000_0000;
const ONE: u32 = 0x3F80_0000;

pub(crate) fn decode_l3d2_model(bytes: &[u8]) -> Result<ModelAsset3d, Asset3dError> {
    let (view, bundle) = (L3dView::parse(bytes)?, L3dSimBundle::decode(bytes)?);
    let meta = view.meta()?;
    validate_skins(&meta, &bundle.skins)?;
    let chunk = |tag| match view.chunk_entry(tag) {
        Some(_) => view.chunk_bytes(tag),
        None => Ok((&[][..]).into()),
    };
    let (verts, indices) = (chunk(*b"VERT")?, chunk(*b"INDX")?);
    // A pack without morph targets has no list for them.
    let mut morphs = view.decode_morphs()?.into_iter();
    let submeshes = meta
        .submeshes
        .iter()
        .map(|s| submesh(s, &verts, &indices, &morphs.next().unwrap_or_default()))
        .collect::<Result<_, _>>()?;
    let textures = textures(&meta, &chunk(*b"TEXD")?)?;
    Ok(ModelAsset3d {
        fingerprint: bundle.sim_fingerprint,
        sim: bundle.sim,
        submeshes,
        materials: meta.materials.into_iter().map(|m| m.mat).collect(),
        textures,
        skins: bundle.skins,
        clips: bundle.clips,
    })
}

fn slice(bytes: &[u8], start: usize, count: u32, stride: usize) -> Result<&[u8], Asset3dError> {
    (count as usize)
        .checked_mul(stride)
        .and_then(|len| bytes.get(start..start.checked_add(len)?))
        .ok_or(InvalidL3d("chunk range"))
}

fn submesh(
    s: &L3d2SubmeshMeta,
    verts: &[u8],
    indices: &[u8],
    morphs: &[SparseMorphTarget],
) -> Result<SubmeshAsset3d, Asset3dError> {
    let stride = s.vertex_format.byte_stride();
    let vertices = slice(verts, s.vertex_offset as usize, s.vertex_count, stride)?
        .chunks_exact(stride)
        .map(|v| vertex(v, s.vertex_format))
        .collect();
    let indices: Vec<u32> = match s.lods.first() {
        None => Vec::new(),
        Some(lod) => {
            let width = s.index_width.byte_stride();
            let start = (lod.index_offset as usize)
                .checked_mul(width)
                .and_then(|o| o.checked_add(s.index_byte_offset as usize))
                .ok_or(InvalidL3d("chunk range"))?;
            let raw = slice(indices, start, lod.index_count, width)?.chunks_exact(width);
            match s.index_width {
                IndexWidth::U16 => raw.map(|b| u32::from(half(b, 0))).collect(),
                IndexWidth::U32 => raw.map(|b| word(b, 0)).collect(),
            }
        }
    };
    ensure(indices.iter().all(|&i| i < s.vertex_count), "vertex index")?;
    Ok(SubmeshAsset3d {
        name: s.name.clone(),
        part_order: s.part_order,
        group: s.group,
        material: s.material,
        skin: s.skin,
        bone_palette: s.bone_palette.clone(),
        vertices,
        indices,
        morph_targets: morphs.iter().map(|m| morph(m, s.vertex_count)).collect(),
        default_morph_weights: s.default_morph_weights.clone(),
    })
}

fn half(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}

fn word(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn vertex(v: &[u8], format: VertexFormatId) -> L3dVertexWords {
    let (uv1, skin) = match format {
        VertexFormatId::Static32 => (None, None),
        VertexFormatId::StaticUv1_40 => (Some(32), None),
        VertexFormatId::Skinned44 => (None, Some(32)),
        VertexFormatId::SkinnedUv1_52 => (Some(32), Some(40)),
    };
    let (normal, tangent) = tangent_frame([12, 14, 16, 18].map(|o| half(v, o) as i16));
    L3dVertexWords {
        pos: [word(v, 0), word(v, 4), word(v, 8)],
        normal,
        uv0: [word(v, 24), word(v, 28)],
        tangent,
        color_rgba8: word(v, 20),
        uv1: uv1.map_or([0; 2], |o| [word(v, o), word(v, o + 4)]),
        joints_u8x4: skin.map_or(0, |o| word(v, o)),
        weights_unorm16x4: skin.map_or([0; 2], |o| [word(v, o + 4), word(v, o + 8)]),
    }
}

/// The normal and tangent held in a Q-tangent, as the shaders read it.
fn tangent_frame(q: [i16; 4]) -> ([u32; 3], [u32; 4]) {
    let [x, y, z, w] = q.map(i64::from);
    let square = x * x + y * y + z * z + w * w;
    let side = if w < 0 { SIGN | ONE } else { ONE };
    if square == 0 {
        return ([0, 0, ONE], [ONE, 0, 0, side]);
    }
    let part = |n: i64| {
        let q30 = ((n.unsigned_abs() << 30) + square as u64 / 2) / square as u64;
        float_bits(n < 0, q30, -30)
    };
    let normal = [
        part(2 * (x * z + w * y)),
        part(2 * (y * z - w * x)),
        part(square - 2 * (x * x + y * y)),
    ];
    let tangent = [
        part(square - 2 * (y * y + z * z)),
        part(2 * (x * y + w * z)),
        part(2 * (x * z - w * y)),
        side,
    ];
    (normal, tangent)
}

/// The bits of the single-precision number nearest to `magnitude * 2^exp`, ties to even.
fn float_bits(negative: bool, magnitude: u64, exp: i32) -> u32 {
    if magnitude == 0 {
        return 0;
    }
    let top = 63 - magnitude.leading_zeros() as i32;
    // Keep 24 bits, or fewer when the last one would be below the smallest number there is.
    let drop = (top - 23).max(-149 - exp);
    let kept = match drop {
        ..=0 => magnitude << -drop,
        1..=63 => {
            let (whole, rest) = (magnitude >> drop, magnitude & ((1 << drop) - 1));
            let middle = 1u64 << (drop - 1);
            whole + u64::from(rest > middle || (rest == middle && whole & 1 == 1))
        }
        _ => 0,
    } as u32;
    // `kept` includes the leading one, which adds 1 to the exponent, as does rounding up to the next power of two.
    let bits = match kept {
        0..0x80_0000 => kept,
        _ if exp + drop > 104 => 0x7F80_0000,
        _ => (((exp + drop + 149) as u32) << 23) + kept,
    };
    bits | if negative { SIGN } else { 0 }
}

/// `delta * scale`, rounded as a single-precision multiplication rounds it. A scale that is no number counts as 0, as
/// it does when drawing.
fn scaled(delta: i16, scale: u32) -> u32 {
    let (exponent, fraction) = ((scale >> 23) & 0xFF, scale & 0x7F_FFFF);
    if exponent == 0xFF {
        return 0;
    }
    let mantissa = if exponent == 0 {
        fraction
    } else {
        fraction | 1 << 23
    };
    float_bits(
        (delta < 0) != (scale & SIGN != 0),
        u64::from(delta.unsigned_abs()) * u64::from(mantissa),
        exponent.max(1) as i32 - 150,
    )
}

fn morph(m: &SparseMorphTarget, vertex_count: u32) -> MorphTargetAsset3d {
    let dense = |scale: [u32; 3], delta: fn(&SparseMorphDelta) -> Option<[i16; 3]>| {
        if scale == [0; 3] {
            return Vec::new();
        }
        let mut out = vec![[0; 3]; vertex_count as usize];
        for e in &m.entries {
            if let Some(d) = delta(e) {
                out[e.vertex_index as usize] = [0, 1, 2].map(|a| scaled(d[a], scale[a]));
            }
        }
        out
    };
    MorphTargetAsset3d {
        name: m.name.clone(),
        pos_deltas: dense(m.pos_scale, |e| Some(e.dpos)),
        normal_deltas: dense(m.nrm_scale, |e| e.dnrm),
        tangent_deltas: dense(m.tan_scale, |e| e.dtan),
    }
}

/// The largest size of every texture, as four channels in the places that glTF gives them.
fn textures(meta: &L3d2Meta, texd: &[u8]) -> Result<Vec<DecodedTexture3d>, Asset3dError> {
    let is_metal_rough = |i: usize| {
        meta.materials
            .iter()
            .any(|m| m.mr_is_rg && m.mat.metallic_roughness_tex == Some(i as u32))
    };
    let all = meta.textures.iter().enumerate();
    all.map(|(i, t)| texture(t, is_metal_rough(i), texd))
        .collect()
}

fn texture(
    t: &L3d2TexDesc,
    metal_rough: bool,
    texd: &[u8],
) -> Result<DecodedTexture3d, Asset3dError> {
    let mip = t.mips.first().ok_or(InvalidL3d("texture has no mips"))?;
    let (width, height) = (u32::from(mip.width), u32::from(mip.height));
    let raw = slice(texd, mip.byte_offset as usize, mip.byte_len, 1)?;
    let (format, pixels) = match t.format {
        TexFormat::Rgba8Srgb | TexFormat::Rgba8 | TexFormat::Rg8 | TexFormat::R8 => {
            (t.format, raw.into())
        }
        _ => {
            let (format, pixels) =
                decode_block_mip(t.format, raw, width, height).map_err(InvalidL3d)?;
            (format, std::borrow::Cow::Owned(pixels))
        }
    };
    let channels = match format {
        TexFormat::R8 => 1,
        TexFormat::Rg8 => 2,
        _ => 4,
    };
    let want = u64::from(width) * u64::from(height) * channels as u64;
    ensure(pixels.len() as u64 == want, "texture length")?;
    let rgba = match format {
        TexFormat::R8 => pixels.iter().flat_map(|&v| [v, v, v, 255]).collect(),
        // Roughness is green and metalness is blue.
        TexFormat::Rg8 if metal_rough => {
            let px = pixels.chunks_exact(2);
            px.flat_map(|p| [255, p[0], p[1], 255]).collect()
        }
        TexFormat::Rg8 => {
            let third = |p: &[u8]| match t.mip_kind {
                MipKind::Normal => normal_z(p[0], p[1]),
                _ => 0,
            };
            let px = pixels.chunks_exact(2);
            px.flat_map(|p| [p[0], p[1], third(p), 255]).collect()
        }
        _ => pixels.into_owned(),
    };
    Ok(DecodedTexture3d {
        width,
        height,
        rgba,
    })
}

/// The blue of a unit normal whose red and green are `x` and `y`.
fn normal_z(x: u8, y: u8) -> u8 {
    let [x, y] = [x, y].map(|v| 2 * i32::from(v) - 255);
    let z = (255 * 255 - x * x - y * y).max(0).isqrt();
    ((z + 256) / 2).min(255) as u8
}
