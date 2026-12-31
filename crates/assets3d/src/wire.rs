use crate::animation::MAX_SKIN_JOINTS;
use crate::schema::GlbJsonRoot;
use thiserror::Error;

pub const GLB_MAGIC: u32 = 0x4654_6C67;
pub const GLB_VERSION: u32 = 2;
pub const CHUNK_JSON: u32 = 0x4E4F_534A;
pub const CHUNK_BIN: u32 = 0x004E_4942;

#[derive(Debug, Error)]
pub enum Asset3dError {
    #[error("invalid GLB magic")]
    BadMagic,
    #[error("unsupported GLB version {0}")]
    UnsupportedVersion(u32),
    #[error("GLB length mismatch")]
    LengthMismatch,
    #[error("GLB chunk overflow")]
    ChunkOverflow,
    #[error("missing leading JSON chunk")]
    MissingJsonChunk,
    #[error("duplicate {0} chunk")]
    DuplicateChunk(&'static str),
    #[error("invalid UTF-8 in JSON chunk")]
    InvalidUtf8,
    #[error("invalid GLB JSON: {0}")]
    InvalidJson(#[from] serde_json::Error),
    #[error("invalid decimal: {0}")]
    InvalidDecimal(String),
    #[error("decimal out of range: {0}")]
    DecimalOutOfRange(String),
    #[error("buffer view or accessor bounds overflow")]
    BufferBoundsOverflow,
    #[error("node hierarchy contains a cycle")]
    NodeCycle,
    #[error("vertex position is NaN or infinite")]
    NonFiniteVertex,
    #[error("index out of bounds")]
    IndexOutOfBounds,
    #[error("invalid triangle count")]
    InvalidTriangleCount,
    #[error("node rotation is not unit length")]
    NonUnitQuaternion,
    #[error("invalid accessor: {0}")]
    InvalidAccessor(&'static str),
    #[error("conflicting asset and scene renderForward")]
    ConflictingForward,
    #[error("invalid renderForward value: {0}")]
    InvalidForward(String),
    #[error("too many equipment groups ({count} exceeds 64)")]
    TooManyEquipmentGroups { count: usize },
    #[error("unsupported required extension: {0}")]
    UnsupportedRequiredExtension(String),
    #[error("unsupported optional extension in strict mode: {0}")]
    UnsupportedUsedExtension(String),
    #[error("invalid PNG texture: {0}")]
    InvalidTexture(String),
    #[error("too many morph targets ({count} exceeds 256)")]
    TooManyMorphTargets { count: usize },
    #[error("a skin has {count} joints, and a file can have at most {MAX_SKIN_JOINTS} in one")]
    TooManyJoints { count: usize },
    #[error("duplicate skin joint node {node}")]
    DuplicateJoint { node: u32 },
    #[error("animation keyframe times are not strictly increasing")]
    NonIncreasingKeyTimes,
    #[error("animation sampler output count mismatch")]
    AnimOutputCountMismatch,
    #[error("invalid skin or animation: {0}")]
    InvalidSkin(&'static str),
    #[error("joint {joint:?}: {problem}")]
    BadJointRule { joint: String, problem: String },
    #[error("invalid L3D binary: {0}")]
    InvalidL3d(&'static str),
}

#[derive(Clone, Debug)]
pub struct RawGlbChunks<'a> {
    pub root: GlbJsonRoot,
    pub bin: &'a [u8],
}

fn u32_le(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

pub fn parse_glb_chunks(bytes: &[u8]) -> Result<RawGlbChunks<'_>, Asset3dError> {
    if bytes.len() < 4 {
        return Err(Asset3dError::LengthMismatch);
    }
    if u32_le(bytes, 0) != GLB_MAGIC {
        return Err(Asset3dError::BadMagic);
    }
    if bytes.len() < 12 || u32_le(bytes, 8) as usize != bytes.len() {
        return Err(Asset3dError::LengthMismatch);
    }
    let version = u32_le(bytes, 4);
    if version != GLB_VERSION {
        return Err(Asset3dError::UnsupportedVersion(version));
    }
    let (mut off, mut json, mut bin) = (12usize, None, None);
    while off < bytes.len() {
        let hdr = off.checked_add(8).ok_or(Asset3dError::ChunkOverflow)?;
        if hdr > bytes.len() {
            return Err(Asset3dError::LengthMismatch);
        }
        let end = hdr
            .checked_add(u32_le(bytes, off) as usize)
            .ok_or(Asset3dError::ChunkOverflow)?;
        if end > bytes.len() {
            return Err(Asset3dError::LengthMismatch);
        }
        match u32_le(bytes, off + 4) {
            CHUNK_JSON if json.is_some() => return Err(Asset3dError::DuplicateChunk("JSON")),
            CHUNK_JSON if off != 12 => return Err(Asset3dError::MissingJsonChunk),
            CHUNK_JSON => json = Some(&bytes[hdr..end]),
            CHUNK_BIN if json.is_none() => return Err(Asset3dError::MissingJsonChunk),
            CHUNK_BIN if bin.is_some() => return Err(Asset3dError::DuplicateChunk("BIN")),
            CHUNK_BIN => bin = Some(&bytes[hdr..end]),
            _ => {}
        }
        off = end;
    }
    let text = std::str::from_utf8(json.ok_or(Asset3dError::MissingJsonChunk)?)
        .map_err(|_| Asset3dError::InvalidUtf8)?;
    Ok(RawGlbChunks {
        root: serde_json::from_str(text)?,
        bin: bin.unwrap_or(&[]),
    })
}
