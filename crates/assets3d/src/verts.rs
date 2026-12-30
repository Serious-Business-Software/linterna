use crate::accessor::ParsedGlb;
use crate::animation::fx_word;
use crate::forward::AuthoredForward;
use crate::morph::MorphTargetAsset3d;
use crate::pieces::weight;
use crate::schema::GlbPrimitive;
use crate::wire::Asset3dError;
use fixed::Fx;

pub const L3D_MAGIC: [u8; 4] = *b"L3D1";

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct L3dVertexWords {
    pub pos: [u32; 3],
    pub normal: [u32; 3],
    pub uv0: [u32; 2],
    pub tangent: [u32; 4],
    pub color_rgba8: u32,
    pub uv1: [u32; 2],
    pub joints_u8x4: u32,
    pub weights_unorm16x4: [u32; 2],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubmeshAsset3d {
    pub name: String,
    pub part_order: Option<u32>,
    pub group: u8,
    pub material: Option<u16>,
    pub skin: Option<u16>,
    pub bone_palette: Vec<u16>,
    pub vertices: Vec<L3dVertexWords>,
    pub indices: Vec<u32>,
    pub morph_targets: Vec<MorphTargetAsset3d>,
    pub default_morph_weights: Vec<Fx>,
}

fn read_vec2(
    glb: &ParsedGlb<'_>,
    idx: Option<u32>,
    vc: usize,
) -> Result<Vec<[u32; 2]>, Asset3dError> {
    let Some(i) = idx else {
        return Ok(vec![[0; 2]; vc]);
    };
    if glb.accessor(i)?.kind != "VEC2" {
        return Err(Asset3dError::InvalidAccessor("UV must be VEC2"));
    }
    Ok(glb
        .read_f32_words(i)?
        .chunks_exact(2)
        .map(|c| [c[0], c[1]])
        .collect())
}

fn check_finite_words(words: &[u32]) -> Result<(), Asset3dError> {
    if words.iter().any(|&w| (w & 0x7F80_0000) == 0x7F80_0000) {
        return Err(Asset3dError::NonFiniteVertex);
    }
    Ok(())
}

fn read_vec3(
    glb: &ParsedGlb<'_>,
    idx: Option<u32>,
    vc: usize,
    fwd: AuthoredForward,
) -> Result<Vec<[u32; 3]>, Asset3dError> {
    let Some(i) = idx else {
        return Ok(vec![[0; 3]; vc]);
    };
    if glb.accessor(i)?.kind != "VEC3" {
        return Err(Asset3dError::InvalidAccessor("attribute must be VEC3"));
    }
    let words = glb.read_f32_words(i)?;
    check_finite_words(&words)?;
    Ok(words
        .chunks_exact(3)
        .map(|c| fwd.turn_f32_words([c[0], c[1], c[2]]))
        .collect())
}

fn read_tan(
    glb: &ParsedGlb<'_>,
    idx: Option<u32>,
    vc: usize,
    fwd: AuthoredForward,
) -> Result<Vec<[u32; 4]>, Asset3dError> {
    let Some(i) = idx else {
        return Ok(vec![[0; 4]; vc]);
    };
    if glb.accessor(i)?.kind != "VEC4" {
        return Err(Asset3dError::InvalidAccessor("TANGENT must be VEC4"));
    }
    let words = glb.read_f32_words(i)?;
    check_finite_words(&words)?;
    Ok(words
        .chunks_exact(4)
        .map(|c| {
            let [x, y, z] = fwd.turn_f32_words([c[0], c[1], c[2]]);
            [x, y, z, c[3]]
        })
        .collect())
}

fn read_colors(glb: &ParsedGlb<'_>, idx: Option<u32>, vc: usize) -> Result<Vec<u32>, Asset3dError> {
    let Some(i) = idx else {
        return Ok(vec![0xFFFF_FFFF; vc]);
    };
    let acc = glb.accessor(i)?;
    let lanes = match acc.kind.as_str() {
        "VEC4" => 4,
        "VEC3" => 3,
        _ => {
            return Err(Asset3dError::InvalidAccessor(
                "COLOR_0 must be VEC3 or VEC4",
            ));
        }
    };
    let step = match acc.component_type {
        5121 => 1,
        5123 => 2,
        5126 => 4,
        _ => return Err(Asset3dError::InvalidAccessor("bad COLOR_0 componentType")),
    };
    let raw = glb.read_accessor_bytes(i)?;
    let mut out = Vec::with_capacity(vc);
    for ch in raw.chunks_exact(lanes * step) {
        let mut c = [255u8; 4];
        for (dst, s) in c.iter_mut().take(lanes).zip(ch.chunks_exact(step)) {
            *dst = match acc.component_type {
                5121 => s[0],
                5123 => (u16::from_le_bytes([s[0], s[1]]) >> 8) as u8,
                _ => {
                    ((fx_word(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))?
                        .0
                        .clamp(0, 65536)
                        * 255
                        + 32768)
                        >> 16) as u8
                }
            };
        }
        out.push(u32::from_le_bytes(c));
    }
    Ok(out)
}

fn read_joints(
    glb: &ParsedGlb<'_>,
    idx: Option<u32>,
    vc: usize,
) -> Result<Vec<[u16; 4]>, Asset3dError> {
    let Some(i) = idx else {
        return Ok(vec![[0; 4]; vc]);
    };
    let acc = glb.accessor(i)?;
    if acc.kind != "VEC4" {
        return Err(Asset3dError::InvalidSkin("JOINTS_0 must be VEC4"));
    }
    let ct = acc.component_type;
    let raw = glb.read_accessor_bytes(i)?;
    match ct {
        5121 => Ok(raw
            .chunks_exact(4)
            .map(|c| [c[0], c[1], c[2], c[3]].map(u16::from))
            .collect()),
        5123 => Ok(raw
            .chunks_exact(8)
            .map(|c| [0, 2, 4, 6].map(|k| u16::from_le_bytes([c[k], c[k + 1]])))
            .collect()),
        _ => Err(Asset3dError::InvalidSkin("JOINTS_0 must be u8 or u16")),
    }
}

fn read_weights(
    glb: &ParsedGlb<'_>,
    idx: Option<u32>,
    vc: usize,
    skinned: bool,
) -> Result<Vec<[u32; 2]>, Asset3dError> {
    let Some(i) = idx else {
        return Ok(vec![if skinned { [65535, 0] } else { [0, 0] }; vc]);
    };
    let acc = glb.accessor(i)?;
    if acc.kind != "VEC4" {
        return Err(Asset3dError::InvalidSkin("WEIGHTS_0 must be VEC4"));
    }
    let ct = acc.component_type;
    let raw = glb.read_accessor_bytes(i)?;
    let pack = |w: [u16; 4]| {
        [
            u32::from(w[0]) | (u32::from(w[1]) << 16),
            u32::from(w[2]) | (u32::from(w[3]) << 16),
        ]
    };
    match ct {
        5123 => Ok(raw
            .chunks_exact(8)
            .map(|c| {
                pack([
                    u16::from_le_bytes([c[0], c[1]]),
                    u16::from_le_bytes([c[2], c[3]]),
                    u16::from_le_bytes([c[4], c[5]]),
                    u16::from_le_bytes([c[6], c[7]]),
                ])
            })
            .collect()),
        5121 => Ok(raw
            .chunks_exact(4)
            .map(|c| {
                pack([c[0], c[1], c[2], c[3]].map(|x| ((u32::from(x) * 65535 + 127) / 255) as u16))
            })
            .collect()),
        5126 => raw
            .chunks_exact(16)
            .map(|c| {
                let mut w = [0u16; 4];
                for (dst, p) in w.iter_mut().zip(c.chunks_exact(4)) {
                    let f = fx_word(u32::from_le_bytes([p[0], p[1], p[2], p[3]]))?
                        .0
                        .clamp(0, 65536) as u32;
                    *dst = ((f * 65535 + 32768) >> 16) as u16;
                }
                Ok(pack(w))
            })
            .collect(),
        _ => Err(Asset3dError::InvalidSkin("unsupported WEIGHTS_0 type")),
    }
}

/// The vertices and indices of a mesh. It is an error if a joint past the 256th of the skin moves one of them.
pub fn build_submesh_vertices(
    glb: &ParsedGlb<'_>,
    prim: &GlbPrimitive,
    fwd: AuthoredForward,
    skinned: bool,
) -> Result<(Vec<L3dVertexWords>, Vec<u32>), Asset3dError> {
    match build_vertices(glb, prim, fwd, skinned)? {
        (vertices, indices, None) => Ok((vertices, indices)),
        _ => Err(Asset3dError::InvalidSkin("joint index > 255")),
    }
}

/// The vertices, the indices, and the joints of each vertex if some of them do not fit in it.
type WideVertices = (Vec<L3dVertexWords>, Vec<u32>, Option<Vec<[u16; 4]>>);

pub(crate) fn build_vertices(
    glb: &ParsedGlb<'_>,
    prim: &GlbPrimitive,
    fwd: AuthoredForward,
    skinned: bool,
) -> Result<WideVertices, Asset3dError> {
    let &pos_idx = prim
        .attributes
        .get("POSITION")
        .ok_or(Asset3dError::InvalidAccessor("missing POSITION"))?;
    let pos_acc = glb.accessor(pos_idx)?;
    if pos_acc.buffer_view.is_none() {
        return Err(Asset3dError::InvalidAccessor("POSITION missing bufferView"));
    }
    let vc = pos_acc.count as usize;
    let pos = read_vec3(glb, Some(pos_idx), vc, fwd)?;
    let nrm = read_vec3(glb, prim.attributes.get("NORMAL").copied(), vc, fwd)?;
    let uv0 = read_vec2(glb, prim.attributes.get("TEXCOORD_0").copied(), vc)?;
    let tan = read_tan(glb, prim.attributes.get("TANGENT").copied(), vc, fwd)?;
    let col = read_colors(glb, prim.attributes.get("COLOR_0").copied(), vc)?;
    let uv1 = read_vec2(glb, prim.attributes.get("TEXCOORD_1").copied(), vc)?;
    let jnt = read_joints(glb, prim.attributes.get("JOINTS_0").copied(), vc)?;
    let wgt = read_weights(glb, prim.attributes.get("WEIGHTS_0").copied(), vc, skinned)?;
    let verts = (0..vc)
        .map(|i| L3dVertexWords {
            pos: pos[i],
            normal: nrm[i],
            uv0: uv0[i],
            tangent: tan[i],
            color_rgba8: col[i],
            uv1: uv1[i],
            joints_u8x4: u32::from_le_bytes(jnt[i].map(|j| u8::try_from(j).unwrap_or(0))),
            weights_unorm16x4: wgt[i],
        })
        .collect();
    let indices = match prim.indices {
        Some(idx) => glb.read_indices(idx)?,
        None => (0..vc as u32).collect(),
    };
    let moves = |(j, w): (&[u16; 4], &[u32; 2])| (0..4).any(|s| j[s] > 255 && weight(*w, s) > 0);
    let wide = skinned && jnt.iter().zip(&wgt).any(moves);
    Ok((verts, indices, wide.then_some(jnt)))
}
