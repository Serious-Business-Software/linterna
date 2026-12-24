use crate::schema::{GlbAccessor, GlbBufferView, GlbJsonRoot};
use crate::wire::{Asset3dError, RawGlbChunks};
use fixed::{Ieee754Error, Vec3Fx, ieee754_u32_to_fx};

#[derive(Clone, Debug)]
pub struct ParsedGlb<'a> {
    pub root: GlbJsonRoot,
    pub bin: &'a [u8],
}

pub(crate) fn comp_size(t: u32) -> Result<usize, Asset3dError> {
    match t {
        5120 | 5121 => Ok(1),
        5122 | 5123 => Ok(2),
        5125 | 5126 => Ok(4),
        _ => Err(Asset3dError::InvalidAccessor("unsupported componentType")),
    }
}

pub(crate) fn kind_lanes(k: &str) -> Result<usize, Asset3dError> {
    match k {
        "SCALAR" => Ok(1),
        "VEC2" => Ok(2),
        "VEC3" => Ok(3),
        "VEC4" | "MAT2" => Ok(4),
        "MAT3" => Ok(9),
        "MAT4" => Ok(16),
        _ => Err(Asset3dError::InvalidAccessor("unsupported accessor type")),
    }
}

fn span_end(off: u32, len: usize, cap: usize) -> Result<usize, Asset3dError> {
    (off as usize)
        .checked_add(len)
        .filter(|&e| e <= cap)
        .ok_or(Asset3dError::BufferBoundsOverflow)
}

fn get_bv(root: &GlbJsonRoot, idx: u32) -> Result<&GlbBufferView, Asset3dError> {
    root.buffer_views
        .get(idx as usize)
        .filter(|bv| bv.buffer == 0)
        .ok_or(Asset3dError::BufferBoundsOverflow)
}

fn bv_slice<'a>(root: &GlbJsonRoot, bin: &'a [u8], idx: u32) -> Result<&'a [u8], Asset3dError> {
    let bv = get_bv(root, idx)?;
    let end = span_end(bv.byte_offset, bv.byte_length as usize, bin.len())?;
    Ok(&bin[bv.byte_offset as usize..end])
}

fn check_mul_bv(
    root: &GlbJsonRoot,
    bv: u32,
    off: u32,
    n: u32,
    elem: usize,
) -> Result<(), Asset3dError> {
    let len = (n as usize)
        .checked_mul(elem)
        .ok_or(Asset3dError::BufferBoundsOverflow)?;
    span_end(off, len, get_bv(root, bv)?.byte_length as usize)?;
    Ok(())
}

fn read_uint(b: &[u8], comp_type: u32) -> Result<u32, Asset3dError> {
    match comp_type {
        5121 => Ok(u32::from(b[0])),
        5123 => Ok(u32::from(u16::from_le_bytes([b[0], b[1]]))),
        5125 => Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
        _ => Err(Asset3dError::InvalidAccessor("unsupported index type")),
    }
}

const MAX_OMITTED_BV_COUNT: u32 = 1_048_576;
const MAX_OMITTED_BV_BYTES: usize = 16 * 1024 * 1024;

pub(crate) fn validate_accessors(root: &GlbJsonRoot, bin: &[u8]) -> Result<(), Asset3dError> {
    for (i, bv) in root.buffer_views.iter().enumerate() {
        bv_slice(root, bin, i as u32)?;
        if bv.byte_stride == Some(0) {
            return Err(Asset3dError::InvalidAccessor("zero byteStride"));
        }
    }
    for acc in &root.accessors {
        let elem = comp_size(acc.component_type)? * kind_lanes(&acc.kind)?;
        if let Some(bv_idx) = acc.buffer_view {
            let bv = get_bv(root, bv_idx)?;
            let stride = bv.byte_stride.unwrap_or(elem as u32) as usize;
            if stride < elem {
                return Err(Asset3dError::BufferBoundsOverflow);
            }
            let tail = match acc.count {
                0 => 0,
                n => (n as usize - 1)
                    .checked_mul(stride)
                    .and_then(|s| s.checked_add(elem))
                    .ok_or(Asset3dError::BufferBoundsOverflow)?,
            };
            span_end(acc.byte_offset, tail, bv.byte_length as usize)?;
        } else if acc.count > MAX_OMITTED_BV_COUNT
            || (acc.count as usize)
                .checked_mul(elem)
                .is_none_or(|b| b > MAX_OMITTED_BV_BYTES)
        {
            return Err(Asset3dError::BufferBoundsOverflow);
        }
        if let Some(sp) = &acc.sparse {
            if sp.count > acc.count {
                return Err(Asset3dError::BufferBoundsOverflow);
            }
            let isz = match sp.indices.component_type {
                5121 => 1,
                5123 => 2,
                5125 => 4,
                _ => return Err(Asset3dError::InvalidAccessor("bad sparse index type")),
            };
            check_mul_bv(
                root,
                sp.indices.buffer_view,
                sp.indices.byte_offset,
                sp.count,
                isz,
            )?;
            check_mul_bv(
                root,
                sp.values.buffer_view,
                sp.values.byte_offset,
                sp.count,
                elem,
            )?;
            let idx_s = bv_slice(root, bin, sp.indices.buffer_view)?;
            let ib = sp.indices.byte_offset as usize;
            for i in 0..sp.count as usize {
                let p = ib + i * isz;
                if read_uint(&idx_s[p..p + isz], sp.indices.component_type)? >= acc.count {
                    return Err(Asset3dError::IndexOutOfBounds);
                }
            }
        }
    }
    Ok(())
}

impl<'a> ParsedGlb<'a> {
    pub fn from_chunks(raw: RawGlbChunks<'a>) -> Result<Self, Asset3dError> {
        validate_accessors(&raw.root, raw.bin)?;
        Ok(Self {
            root: raw.root,
            bin: raw.bin,
        })
    }

    pub fn accessor(&self, idx: u32) -> Result<&GlbAccessor, Asset3dError> {
        self.root
            .accessors
            .get(idx as usize)
            .ok_or(Asset3dError::IndexOutOfBounds)
    }

    pub fn read_accessor_bytes(&self, acc_idx: u32) -> Result<Vec<u8>, Asset3dError> {
        let acc = self.accessor(acc_idx)?;
        let elem = comp_size(acc.component_type)? * kind_lanes(&acc.kind)?;
        let total = (acc.count as usize)
            .checked_mul(elem)
            .ok_or(Asset3dError::BufferBoundsOverflow)?;
        if acc.buffer_view.is_none()
            && (acc.count > MAX_OMITTED_BV_COUNT || total > MAX_OMITTED_BV_BYTES)
        {
            return Err(Asset3dError::BufferBoundsOverflow);
        }
        let mut out = vec![0u8; total];
        if let Some(bv_idx) = acc.buffer_view {
            let slice = bv_slice(&self.root, self.bin, bv_idx)?;
            let stride = self.root.buffer_views[bv_idx as usize]
                .byte_stride
                .unwrap_or(elem as u32) as usize;
            let base = acc.byte_offset as usize;
            for i in 0..acc.count as usize {
                let s = base + i * stride;
                out[i * elem..(i + 1) * elem].copy_from_slice(&slice[s..s + elem]);
            }
        }
        if let Some(sp) = &acc.sparse {
            let idx_s = bv_slice(&self.root, self.bin, sp.indices.buffer_view)?;
            let val_s = bv_slice(&self.root, self.bin, sp.values.buffer_view)?;
            let isz = comp_size(sp.indices.component_type)?;
            let (ib, vb) = (
                sp.indices.byte_offset as usize,
                sp.values.byte_offset as usize,
            );
            for i in 0..sp.count as usize {
                let p = ib + i * isz;
                let id = read_uint(&idx_s[p..p + isz], sp.indices.component_type)? as usize;
                out[id * elem..(id + 1) * elem]
                    .copy_from_slice(&val_s[vb + i * elem..vb + (i + 1) * elem]);
            }
        }
        Ok(out)
    }

    pub fn read_indices(&self, acc_idx: u32) -> Result<Vec<u32>, Asset3dError> {
        let acc = self.accessor(acc_idx)?;
        if acc.kind != "SCALAR" || acc.buffer_view.is_none() {
            return Err(Asset3dError::InvalidAccessor(
                "indices must be SCALAR with bufferView",
            ));
        }
        let step = comp_size(acc.component_type)?;
        let raw = self.read_accessor_bytes(acc_idx)?;
        raw.chunks_exact(step)
            .map(|c| read_uint(c, acc.component_type))
            .collect()
    }

    pub fn read_f32_words(&self, acc_idx: u32) -> Result<Vec<u32>, Asset3dError> {
        if self.accessor(acc_idx)?.component_type != 5126 {
            return Err(Asset3dError::InvalidAccessor("expected FLOAT accessor"));
        }
        let raw = self.read_accessor_bytes(acc_idx)?;
        Ok(raw
            .chunks_exact(4)
            .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect())
    }

    pub fn read_vec3_fx(&self, acc_idx: u32) -> Result<Vec<Vec3Fx>, Asset3dError> {
        if self.accessor(acc_idx)?.kind != "VEC3" {
            return Err(Asset3dError::InvalidAccessor("expected VEC3 accessor"));
        }
        let words = self.read_f32_words(acc_idx)?;
        words
            .chunks_exact(3)
            .map(|w| {
                let cvt = |bits: u32| {
                    ieee754_u32_to_fx(bits).map_err(|e| match e {
                        Ieee754Error::Nan | Ieee754Error::Infinite => Asset3dError::NonFiniteVertex,
                        Ieee754Error::OutOfRange => {
                            Asset3dError::DecimalOutOfRange(format!("0x{bits:08x}"))
                        }
                    })
                };
                Ok(Vec3Fx::new(cvt(w[0])?, cvt(w[1])?, cvt(w[2])?))
            })
            .collect()
    }
}
