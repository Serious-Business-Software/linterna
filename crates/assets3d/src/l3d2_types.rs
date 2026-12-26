use crate::wire::Asset3dError;

pub const L3D2_MAGIC: [u8; 4] = *b"L3D2";
pub const L3D2_VERSION: u16 = 2;
pub const MAX_RAW_CHUNK_BYTES: usize = 64 * 1024 * 1024;
pub const L3D2_HEADER_LEN: usize = 128;
pub const L3D2_DIR_ENTRY_LEN: usize = 32;
pub const L3D2_FOOTER_LEN: usize = 32;
pub const MAX_L3D2_CHUNKS: usize = 16;

macro_rules! enum_u8 {
    ($(#[$m:meta])* $name:ident, $label:literal { $($(#[$vm:meta])* $var:ident = $val:expr),+ $(,)? }) => {
        #[repr(u8)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        $(#[$m])*
        pub enum $name { $($(#[$vm])* $var = $val),+ }
        impl $name {
            pub const fn from_u8(v: u8) -> Result<Self, Asset3dError> {
                match v { $($val => Ok(Self::$var),)+ _ => Err(Asset3dError::InvalidL3d($label)) }
            }
        }
    };
}
macro_rules! vertices {
    ($($name:ident => $($f:ident: $t:ty),+ ;)+) => {
        $(
            /// Packed vertex (`pos`/`uv*`: single-precision IEEE-754 words; `weights`: unorm16x4).
            #[repr(C)]
            #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, bytemuck::Pod, bytemuck::Zeroable)]
            pub struct $name { $(pub $f: $t),+ }
        )+
    };
}

enum_u8!(#[derive(Default)] L3d2Profile, "profile" { #[default] Portable = 0, DesktopBc = 1, MobileEtc2 = 2 });
enum_u8!(ChunkCodec, "codec" { Raw = 0, Deflate = 1 });
enum_u8!(VertexFormatId, "vertex format" { Static32 = 0, StaticUv1_40 = 1, Skinned44 = 2, SkinnedUv1_52 = 3 });
enum_u8!(IndexWidth, "index width" { U16 = 0, U32 = 1 });
enum_u8!(TexFormat, "texture format" {
    Rgba8Srgb = 0, Rgba8 = 1, Rg8 = 2, R8 = 3, Bc1Srgb = 4, Bc3Srgb = 5, Bc4 = 6, Bc5 = 7,
    Etc2Rgb8Srgb = 8, Etc2Rgb8A1Srgb = 9, Etc2Rgba8Srgb = 10, EacR11 = 11, EacRg11 = 12,
});
enum_u8!(MipKind, "mip kind" { Color = 0, CutOut = 1, Linear = 2, Normal = 3 });

impl VertexFormatId {
    pub const fn byte_stride(self) -> usize {
        [32, 40, 44, 52][self as usize]
    }
}
impl IndexWidth {
    pub const fn byte_stride(self) -> usize {
        [2, 4][self as usize]
    }
}

vertices! {
    L3dStaticVertex => pos: [u32; 3], qtangent: [i16; 4], color: [u8; 4], uv0: [u32; 2];
    L3dStaticUv1Vertex => pos: [u32; 3], qtangent: [i16; 4], color: [u8; 4], uv0: [u32; 2], uv1: [u32; 2];
    L3dSkinnedVertex => pos: [u32; 3], qtangent: [i16; 4], color: [u8; 4], uv0: [u32; 2], joints: [u8; 4], weights: [u16; 4];
    L3dSkinnedUv1Vertex => pos: [u32; 3], qtangent: [i16; 4], color: [u8; 4], uv0: [u32; 2], uv1: [u32; 2], joints: [u8; 4], weights: [u16; 4];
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
