//! Decoders for `L3D2` block-compressed mip levels, in integer arithmetic.

mod bcn;
mod etc2;

use crate::l3d2_types::TexFormat;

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

/// Decodes one block-compressed mip level (`w` by `h`) into tightly packed pixels of the returned format: `R8`, `Rg8`
/// or `Rgba8Srgb`.
///
/// Validates non-zero dimensions, arithmetic bounds, and exact compressed block byte length.
pub fn decode_block_mip(
    fmt: TexFormat,
    blocks: &[u8],
    w: u32,
    h: u32,
) -> Result<(TexFormat, Vec<u8>), &'static str> {
    type Decode = fn(&[u8], u32, u32) -> Vec<u8>;
    let (block_bytes, plain, decode): (usize, TexFormat, Decode) = match fmt {
        TexFormat::Bc1Srgb => (8, TexFormat::Rgba8Srgb, bcn::decode_bc1),
        TexFormat::Bc3Srgb => (16, TexFormat::Rgba8Srgb, bcn::decode_bc3),
        TexFormat::Bc4 => (8, TexFormat::R8, bcn::decode_bc4),
        TexFormat::Bc5 => (16, TexFormat::Rg8, bcn::decode_bc5),
        TexFormat::Etc2Rgb8Srgb => (8, TexFormat::Rgba8Srgb, etc2::decode_etc2_rgb8),
        TexFormat::Etc2Rgb8A1Srgb => (8, TexFormat::Rgba8Srgb, etc2::decode_etc2_rgb8a1),
        TexFormat::Etc2Rgba8Srgb => (16, TexFormat::Rgba8Srgb, etc2::decode_etc2_rgba8),
        TexFormat::EacR11 => (8, TexFormat::R8, etc2::decode_eac_r11),
        TexFormat::EacRg11 => (16, TexFormat::Rg8, etc2::decode_eac_rg11),
        _ => return Err("texture format is not block-compressed"),
    };
    if w == 0 || h == 0 {
        return Err("texture mip dimensions must be non-zero");
    }
    let need = (w.div_ceil(4) as usize)
        .checked_mul(h.div_ceil(4) as usize)
        .and_then(|n| n.checked_mul(block_bytes))
        .ok_or("compressed mip byte size overflow")?;
    if blocks.len() != need {
        return Err("compressed mip byte length mismatch");
    }
    Ok((plain, decode(blocks, w, h)))
}
