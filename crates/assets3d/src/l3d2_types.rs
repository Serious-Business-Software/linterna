use crate::wire::Asset3dError;

pub const L3D2_MAGIC: [u8; 4] = *b"L3D2";
pub const L3D2_VERSION: u16 = 2;
pub const MAX_RAW_CHUNK_BYTES: usize = 64 * 1024 * 1024;
/// The limit for `TEXD`, which holds every texture and mip of a model: a dozen full sets of 2048 px textures stored
/// uncompressed. The pages of a mesh that is loaded piece by piece may be as large.
pub const MAX_RAW_TEXTURE_BYTES: usize = 1024 * 1024 * 1024;

/// The most bytes that the chunk `tag` may hold once inflated.
pub const fn max_raw_chunk_bytes(tag: [u8; 4]) -> usize {
    match &tag {
        b"TEXD" | b"PAGE" => MAX_RAW_TEXTURE_BYTES,
        _ => MAX_RAW_CHUNK_BYTES,
    }
}
pub const L3D2_HEADER_LEN: usize = 128;
pub const L3D2_DIR_ENTRY_LEN: usize = 32;
pub const L3D2_FOOTER_LEN: usize = 32;
pub const MAX_L3D2_CHUNKS: usize = 16;

#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum L3d2Profile {
    #[default]
    Portable = 0,
    DesktopBc = 1,
    MobileEtc2 = 2,
}
impl L3d2Profile {
    pub const fn from_u8(v: u8) -> Result<Self, Asset3dError> {
        match v {
            0 => Ok(Self::Portable),
            1 => Ok(Self::DesktopBc),
            2 => Ok(Self::MobileEtc2),
            _ => Err(Asset3dError::InvalidL3d("profile")),
        }
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChunkCodec {
    Raw = 0,
    Deflate = 1,
    /// Texture rows as differences from their neighbours, deflated. For `TEXD` only: see [`crate::l3d2_rows`].
    DeflateRows = 2,
}
impl ChunkCodec {
    pub const fn from_u8(v: u8) -> Result<Self, Asset3dError> {
        match v {
            0 => Ok(Self::Raw),
            1 => Ok(Self::Deflate),
            2 => Ok(Self::DeflateRows),
            _ => Err(Asset3dError::InvalidL3d("codec")),
        }
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VertexFormatId {
    Static32 = 0,
    StaticUv1_40 = 1,
    Skinned44 = 2,
    SkinnedUv1_52 = 3,
}
impl VertexFormatId {
    pub const fn from_u8(v: u8) -> Result<Self, Asset3dError> {
        match v {
            0 => Ok(Self::Static32),
            1 => Ok(Self::StaticUv1_40),
            2 => Ok(Self::Skinned44),
            3 => Ok(Self::SkinnedUv1_52),
            _ => Err(Asset3dError::InvalidL3d("vertex format")),
        }
    }
    pub const fn byte_stride(self) -> usize {
        [32, 40, 44, 52][self as usize]
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IndexWidth {
    U16 = 0,
    U32 = 1,
}
impl IndexWidth {
    pub const fn from_u8(v: u8) -> Result<Self, Asset3dError> {
        match v {
            0 => Ok(Self::U16),
            1 => Ok(Self::U32),
            _ => Err(Asset3dError::InvalidL3d("index width")),
        }
    }
    pub const fn byte_stride(self) -> usize {
        [2, 4][self as usize]
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TexFormat {
    Rgba8Srgb = 0,
    Rgba8 = 1,
    Rg8 = 2,
    R8 = 3,
    Bc1Srgb = 4,
    Bc3Srgb = 5,
    Bc4 = 6,
    Bc5 = 7,
    Etc2Rgb8Srgb = 8,
    Etc2Rgb8A1Srgb = 9,
    Etc2Rgba8Srgb = 10,
    EacR11 = 11,
    EacRg11 = 12,
}
impl TexFormat {
    pub const fn from_u8(v: u8) -> Result<Self, Asset3dError> {
        match v {
            0 => Ok(Self::Rgba8Srgb),
            1 => Ok(Self::Rgba8),
            2 => Ok(Self::Rg8),
            3 => Ok(Self::R8),
            4 => Ok(Self::Bc1Srgb),
            5 => Ok(Self::Bc3Srgb),
            6 => Ok(Self::Bc4),
            7 => Ok(Self::Bc5),
            8 => Ok(Self::Etc2Rgb8Srgb),
            9 => Ok(Self::Etc2Rgb8A1Srgb),
            10 => Ok(Self::Etc2Rgba8Srgb),
            11 => Ok(Self::EacR11),
            12 => Ok(Self::EacRg11),
            _ => Err(Asset3dError::InvalidL3d("texture format")),
        }
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MipKind {
    Color = 0,
    CutOut = 1,
    Linear = 2,
    Normal = 3,
}
impl MipKind {
    pub const fn from_u8(v: u8) -> Result<Self, Asset3dError> {
        match v {
            0 => Ok(Self::Color),
            1 => Ok(Self::CutOut),
            2 => Ok(Self::Linear),
            3 => Ok(Self::Normal),
            _ => Err(Asset3dError::InvalidL3d("mip kind")),
        }
    }
}

/// Static 32-byte vertex (`pos`/`uv0`: single-precision IEEE-754 words).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct L3dStaticVertex {
    pub pos: [u32; 3],
    pub qtangent: [i16; 4],
    pub color: [u8; 4],
    pub uv0: [u32; 2],
}
/// Static 40-byte vertex with secondary UV words.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct L3dStaticUv1Vertex {
    pub pos: [u32; 3],
    pub qtangent: [i16; 4],
    pub color: [u8; 4],
    pub uv0: [u32; 2],
    pub uv1: [u32; 2],
}
/// Skinned 44-byte vertex (`weights`: normalized 16-bit unsigned lanes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct L3dSkinnedVertex {
    pub pos: [u32; 3],
    pub qtangent: [i16; 4],
    pub color: [u8; 4],
    pub uv0: [u32; 2],
    pub joints: [u8; 4],
    pub weights: [u16; 4],
}
/// Skinned 52-byte vertex with secondary UV words.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct L3dSkinnedUv1Vertex {
    pub pos: [u32; 3],
    pub qtangent: [i16; 4],
    pub color: [u8; 4],
    pub uv0: [u32; 2],
    pub uv1: [u32; 2],
    pub joints: [u8; 4],
    pub weights: [u16; 4],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct L3d2Header {
    pub header_flags: u16,
    pub profile: L3d2Profile,
    pub chunk_count: u8,
    pub total_byte_len: u32,
    pub sim_fingerprint: [u8; 32],
    pub render_fingerprint: [u8; 32],
    pub sim_sha256: [u8; 32],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChunkEntry {
    pub tag: [u8; 4],
    pub codec: ChunkCodec,
    pub align_log2: u8,
    pub flags: u16,
    pub byte_offset: u32,
    pub stored_len: u32,
    pub raw_len: u32,
    pub crc32: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct L3d2ChunkSpec<'a> {
    pub tag: [u8; 4],
    pub codec: ChunkCodec,
    pub align_log2: u8,
    pub flags: u16,
    pub raw: &'a [u8],
}
