//! `wgpu` formats for `L3D2` block-compressed textures, and the fallback for devices without them.

use assets3d::l3d2_types::TexFormat;
use wgpu::{Features, TextureFormat};

/// Compressed texture format metadata: bytes per 4x4 block, native `wgpu` format, required feature.
pub(crate) fn compressed_info(fmt: TexFormat) -> Option<(u32, TextureFormat, Features)> {
    let bc = Features::TEXTURE_COMPRESSION_BC;
    let etc = Features::TEXTURE_COMPRESSION_ETC2;
    match fmt {
        TexFormat::Bc1Srgb => Some((8, TextureFormat::Bc1RgbaUnormSrgb, bc)),
        TexFormat::Bc3Srgb => Some((16, TextureFormat::Bc3RgbaUnormSrgb, bc)),
        TexFormat::Bc4 => Some((8, TextureFormat::Bc4RUnorm, bc)),
        TexFormat::Bc5 => Some((16, TextureFormat::Bc5RgUnorm, bc)),
        TexFormat::Etc2Rgb8Srgb => Some((8, TextureFormat::Etc2Rgb8UnormSrgb, etc)),
        TexFormat::Etc2Rgb8A1Srgb => Some((8, TextureFormat::Etc2Rgb8A1UnormSrgb, etc)),
        TexFormat::Etc2Rgba8Srgb => Some((16, TextureFormat::Etc2Rgba8UnormSrgb, etc)),
        TexFormat::EacR11 => Some((8, TextureFormat::EacR11Unorm, etc)),
        TexFormat::EacRg11 => Some((16, TextureFormat::EacRg11Unorm, etc)),
        _ => None,
    }
}

/// Decodes one block-compressed mip level (`w` by `h`) into tightly packed uncompressed pixels.
///
/// Validates non-zero dimensions, arithmetic bounds, and exact compressed block byte length.
pub fn decode_block_mip(
    fmt: TexFormat,
    blocks: &[u8],
    w: u32,
    h: u32,
) -> Result<(TextureFormat, Vec<u8>), &'static str> {
    let (plain, pixels) = assets3d::tex_decode::decode_block_mip(fmt, blocks, w, h)?;
    let out = match plain {
        TexFormat::R8 => TextureFormat::R8Unorm,
        TexFormat::Rg8 => TextureFormat::Rg8Unorm,
        _ => TextureFormat::Rgba8UnormSrgb,
    };
    Ok((out, pixels))
}
