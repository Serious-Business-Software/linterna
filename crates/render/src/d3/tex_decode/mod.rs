//! Pure-Rust fallback decoders for `L3D2` block-compressed mip levels.

mod bcn;
mod etc2;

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

fn scatter<const N: usize>(
    blocks: &[u8],
    w: u32,
    h: u32,
    bsz: usize,
    col_major: bool,
    decode_block: impl Fn(&[u8]) -> [[u8; N]; 16],
) -> Vec<u8> {
    let (bw, bh) = (w.div_ceil(4) as usize, h.div_ceil(4) as usize);
    let (ws, hs) = (w as usize, h as usize);
    let mut out = vec![0u8; ws * hs * N];
    for by in 0..bh {
        for bx in 0..bw {
            let tile = decode_block(&blocks[(by * bw + bx) * bsz..][..bsz]);
            for (i, px) in tile.iter().enumerate() {
                let (dx, dy) = if col_major {
                    (i / 4, i % 4)
                } else {
                    (i % 4, i / 4)
                };
                let (x, y) = (bx * 4 + dx, by * 4 + dy);
                if x < ws && y < hs {
                    let off = (y * ws + x) * N;
                    out[off..off + N].copy_from_slice(px);
                }
            }
        }
    }
    out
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
    let (bsz, _, _) = compressed_info(fmt).ok_or("texture format is not block-compressed")?;
    if w == 0 || h == 0 {
        return Err("texture mip dimensions must be non-zero");
    }
    let need = (w.div_ceil(4) as usize)
        .checked_mul(h.div_ceil(4) as usize)
        .and_then(|n| n.checked_mul(bsz as usize))
        .ok_or("compressed mip byte size overflow")?;
    if blocks.len() != need {
        return Err("compressed mip byte length mismatch");
    }
    let (out_fmt, pixels) = match fmt {
        TexFormat::Bc1Srgb => (TextureFormat::Rgba8UnormSrgb, bcn::decode_bc1(blocks, w, h)),
        TexFormat::Bc3Srgb => (TextureFormat::Rgba8UnormSrgb, bcn::decode_bc3(blocks, w, h)),
        TexFormat::Bc4 => (TextureFormat::R8Unorm, bcn::decode_bc4(blocks, w, h)),
        TexFormat::Bc5 => (TextureFormat::Rg8Unorm, bcn::decode_bc5(blocks, w, h)),
        TexFormat::Etc2Rgb8Srgb => (
            TextureFormat::Rgba8UnormSrgb,
            etc2::decode_etc2_rgb8(blocks, w, h),
        ),
        TexFormat::Etc2Rgb8A1Srgb => (
            TextureFormat::Rgba8UnormSrgb,
            etc2::decode_etc2_rgb8a1(blocks, w, h),
        ),
        TexFormat::Etc2Rgba8Srgb => (
            TextureFormat::Rgba8UnormSrgb,
            etc2::decode_etc2_rgba8(blocks, w, h),
        ),
        TexFormat::EacR11 => (TextureFormat::R8Unorm, etc2::decode_eac_r11(blocks, w, h)),
        TexFormat::EacRg11 => (TextureFormat::Rg8Unorm, etc2::decode_eac_rg11(blocks, w, h)),
        _ => return Err("texture format is not block-compressed"),
    };
    Ok((out_fmt, pixels))
}
