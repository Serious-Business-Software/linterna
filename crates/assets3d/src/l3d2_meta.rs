use crate::l3d_dec::{Dec, dec_mat};
use crate::l3d2::L3dView;
use crate::{
    Asset3dError, Asset3dError::InvalidL3d, IndexWidth, MaterialAsset3d, MipKind, TexFormat,
    VertexFormatId,
};
use fixed::Fx;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LodRange3d {
    pub index_offset: u32,
    pub index_count: u32,
    pub max_screen_error_px: u16,
    pub min_distance_fx: Fx,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct L3d2SubmeshMeta {
    pub name: String,
    pub part_order: Option<u32>,
    pub group: u8,
    pub material: Option<u16>,
    pub skin: Option<u16>,
    pub bone_palette: Vec<u16>,
    pub vertex_format: VertexFormatId,
    pub vertex_offset: u32,
    pub vertex_count: u32,
    pub index_width: IndexWidth,
    pub index_byte_offset: u32,
    pub lods: Vec<LodRange3d>,
    pub morph_names: Vec<String>,
    pub default_morph_weights: Vec<Fx>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct L3d2MaterialMeta {
    pub mat: MaterialAsset3d,
    pub normal_is_rg: bool,
    pub mr_is_rg: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct L3d2MipSlice {
    pub byte_offset: u32,
    pub byte_len: u32,
    pub width: u16,
    pub height: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct L3d2TexDesc {
    pub width: u16,
    pub height: u16,
    pub format: TexFormat,
    pub mip_kind: MipKind,
    pub mips: Vec<L3d2MipSlice>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct L3d2Meta {
    pub submeshes: Vec<L3d2SubmeshMeta>,
    pub materials: Vec<L3d2MaterialMeta>,
    pub textures: Vec<L3d2TexDesc>,
}

pub(crate) fn ensure(cond: bool, msg: &'static str) -> Result<(), Asset3dError> {
    cond.then_some(()).ok_or(InvalidL3d(msg))
}

fn add(a: usize, b: usize) -> Result<usize, Asset3dError> {
    a.checked_add(b).ok_or(InvalidL3d("bounds overflow"))
}

pub(crate) fn validate_meta(
    m: &L3d2Meta,
    vert_len: usize,
    indx_len: usize,
    texd_len: usize,
) -> Result<(), Asset3dError> {
    for mm in &m.materials {
        let mt = &mm.mat;
        for tex in [
            mt.base_color_tex,
            mt.normal_tex,
            mt.metallic_roughness_tex,
            mt.occlusion_tex,
            mt.emissive_tex,
        ]
        .into_iter()
        .flatten()
        {
            ensure((tex as usize) < m.textures.len(), "material tex")?;
        }
    }
    for mip in m.textures.iter().flat_map(|t| &t.mips) {
        let end = add(mip.byte_offset as usize, mip.byte_len as usize)?;
        ensure(end <= texd_len, "tex mip bounds")?;
    }
    for s in &m.submeshes {
        ensure(
            s.material
                .is_none_or(|i| usize::from(i) < m.materials.len()),
            "material index",
        )?;
        ensure(
            s.default_morph_weights.is_empty()
                || s.default_morph_weights.len() == s.morph_names.len(),
            "morph weights",
        )?;
        ensure(
            s.vertex_offset.is_multiple_of(4)
                && (s.index_byte_offset as usize).is_multiple_of(s.index_width.byte_stride()),
            "offset align",
        )?;
        let vb = (s.vertex_count as usize)
            .checked_mul(s.vertex_format.byte_stride())
            .ok_or(InvalidL3d("vertex overflow"))?;
        ensure(
            add(s.vertex_offset as usize, vb)? <= vert_len,
            "vertex bounds",
        )?;
        for l in &s.lods {
            let ib = add(l.index_offset as usize, l.index_count as usize)?
                .checked_mul(s.index_width.byte_stride())
                .ok_or(InvalidL3d("index overflow"))?;
            ensure(
                add(s.index_byte_offset as usize, ib)? <= indx_len,
                "index bounds",
            )?;
        }
    }
    Ok(())
}

impl<'a> L3dView<'a> {
    pub fn meta(&self) -> Result<L3d2Meta, Asset3dError> {
        let chunk_len = |tag| {
            self.chunk_entry(tag)
                .map(|e| e.raw_len as usize)
                .ok_or(InvalidL3d("missing chunk"))
        };
        let (vl, il, tl) = (
            chunk_len(*b"VERT")?,
            chunk_len(*b"INDX")?,
            chunk_len(*b"TEXD")?,
        );
        let meta = Self::read_meta(&self.chunk_bytes(*b"META")?)?;
        validate_meta(&meta, vl, il, tl)?;
        Ok(meta)
    }

    /// Reads `META` without checking what it says against the other chunks.
    pub(crate) fn read_meta(raw: &[u8]) -> Result<L3d2Meta, Asset3dError> {
        let mut d = Dec(raw);
        let submeshes = d.vec(38, |d| {
            Ok(L3d2SubmeshMeta {
                name: d.str()?,
                part_order: d.opt(Dec::u32)?,
                group: d.u8()?,
                material: d.opt(Dec::u16)?,
                skin: d.opt(Dec::u16)?,
                bone_palette: d.vec(2, Dec::u16)?,
                vertex_format: VertexFormatId::from_u8(d.u8()?)?,
                vertex_offset: d.u32()?,
                vertex_count: d.u32()?,
                index_width: IndexWidth::from_u8(d.u8()?)?,
                index_byte_offset: d.u32()?,
                lods: d.vec(14, |d| {
                    Ok(LodRange3d {
                        index_offset: d.u32()?,
                        index_count: d.u32()?,
                        max_screen_error_px: d.u16()?,
                        min_distance_fx: d.fx()?,
                    })
                })?,
                morph_names: d.vec(4, Dec::str)?,
                default_morph_weights: d.vec(4, Dec::fx)?,
            })
        })?;
        let materials = d.vec(48, |d| {
            Ok(L3d2MaterialMeta {
                mat: dec_mat(d)?,
                normal_is_rg: d.flag()?,
                mr_is_rg: d.flag()?,
            })
        })?;
        let textures = d.vec(10, |d| {
            Ok(L3d2TexDesc {
                width: d.u16()?,
                height: d.u16()?,
                format: TexFormat::from_u8(d.u8()?)?,
                mip_kind: MipKind::from_u8(d.u8()?)?,
                mips: d.vec(12, |d| {
                    Ok(L3d2MipSlice {
                        byte_offset: d.u32()?,
                        byte_len: d.u32()?,
                        width: d.u16()?,
                        height: d.u16()?,
                    })
                })?,
            })
        })?;
        ensure(d.0.is_empty(), "trailing")?;
        Ok(L3d2Meta {
            submeshes,
            materials,
            textures,
        })
    }
}
