//! `ChunkCodec::DeflateRows`: each texel stored as its difference from the texels before it, as PNG does, so that
//! uncompressed textures deflate well.
//!
//! The deflated bytes are one byte for each stored level, in the order of `META`, saying which difference it uses, and
//! then the texture bytes at their usual offsets.

use crate::l3d2_meta::{L3d2TexDesc, ensure};
use crate::l3d2_types::TexFormat;
use crate::wire::Asset3dError;
use miniz_oxide::deflate;

const PLAIN: u8 = 0;
const LEFT: u8 = 1;
const UP: u8 = 2;
/// Left, up or up-left: whichever is nearest to `left + up - up-left`.
const PAETH: u8 = 3;

const TRIAL_LEVEL: u8 = 1;

/// Where a stored level is in the texture bytes, and its bytes for each row and texel.
struct Level {
    start: usize,
    end: usize,
    row: usize,
    texel: usize,
}

pub(crate) fn level_count(textures: &[L3d2TexDesc]) -> usize {
    textures.iter().map(|t| t.mips.len()).sum()
}

/// Every stored level. They must be uncompressed, in order and apart, so that none is undone twice.
fn levels(textures: &[L3d2TexDesc], len: usize) -> Result<Vec<Level>, Asset3dError> {
    let mut out: Vec<Level> = Vec::with_capacity(level_count(textures));
    for t in textures {
        let texel = match t.format {
            TexFormat::Rgba8Srgb | TexFormat::Rgba8 => 4,
            TexFormat::Rg8 => 2,
            TexFormat::R8 => 1,
            _ => return Err(Asset3dError::InvalidL3d("rows of a compressed texture")),
        };
        for m in &t.mips {
            let row = usize::from(m.width) * texel;
            let (start, bytes) = (m.byte_offset as usize, m.byte_len as usize);
            let end = start.saturating_add(bytes);
            ensure(
                row > 0 && Some(bytes) == row.checked_mul(usize::from(m.height)),
                "texture rows",
            )?;
            ensure(
                start >= out.last().map_or(0, |l| l.end) && end <= len,
                "texture rows",
            )?;
            out.push(Level {
                start,
                end,
                row,
                texel,
            });
        }
    }
    Ok(out)
}

fn paeth(left: u8, up: u8, corner: u8) -> u8 {
    let [a, b, c] = [left, up, corner].map(i16::from);
    let (to_left, to_up, to_corner) = ((b - c).abs(), (a - c).abs(), (a + b - 2 * c).abs());
    if to_left <= to_up && to_left <= to_corner {
        left
    } else if to_up <= to_corner {
        up
    } else {
        corner
    }
}

fn differences(texels: &[u8], level: &Level, kind: u8) -> Vec<u8> {
    let (row, texel) = (level.row, level.texel);
    let at = |i: usize| {
        let (has_left, has_up) = (i % row >= texel, i >= row);
        let left = if has_left { texels[i - texel] } else { 0 };
        let up = if has_up { texels[i - row] } else { 0 };
        let guess = match kind {
            LEFT => left,
            UP => up,
            PAETH if has_left && has_up => paeth(left, up, texels[i - row - texel]),
            PAETH => paeth(left, up, 0),
            _ => 0,
        };
        texels[i].wrapping_sub(guess)
    };
    (0..texels.len()).map(at).collect()
}

/// The bytes that a `DeflateRows` chunk deflates for `texd`, each level stored the way that deflates smallest.
pub fn encode_texture_rows(textures: &[L3d2TexDesc], texd: &[u8]) -> Result<Vec<u8>, Asset3dError> {
    let levels = levels(textures, texd.len())?;
    let mut out = vec![PLAIN; levels.len()];
    out.extend_from_slice(texd);
    for (i, level) in levels.iter().enumerate() {
        let best = [PLAIN, LEFT, UP, PAETH]
            .map(|kind| {
                (
                    kind,
                    differences(&texd[level.start..level.end], level, kind),
                )
            })
            .into_iter()
            .min_by_key(|(_, bytes)| deflate::compress_to_vec(bytes, TRIAL_LEVEL).len());
        if let Some((kind, bytes)) = best {
            out[i] = kind;
            out[levels.len() + level.start..levels.len() + level.end].copy_from_slice(&bytes);
        }
    }
    Ok(out)
}

/// Undoes [`encode_texture_rows`].
pub(crate) fn decode_texture_rows(
    textures: &[L3d2TexDesc],
    mut stored: Vec<u8>,
) -> Result<Vec<u8>, Asset3dError> {
    let count = level_count(textures);
    ensure(stored.len() >= count, "texture rows")?;
    let kinds: Vec<u8> = stored.drain(..count).collect();
    for (level, kind) in levels(textures, stored.len())?.iter().zip(kinds) {
        let texels = &mut stored[level.start..level.end];
        match level.texel {
            4 => undo::<4>(texels, level.row, kind)?,
            2 => undo::<2>(texels, level.row, kind)?,
            _ => undo::<1>(texels, level.row, kind)?,
        }
    }
    Ok(stored)
}

fn undo<const N: usize>(texels: &mut [u8], row: usize, kind: u8) -> Result<(), Asset3dError> {
    ensure(kind <= PAETH, "texture row kind")?;
    if kind == PLAIN {
        return Ok(());
    }
    let zeros = vec![0; row];
    for start in (0..texels.len()).step_by(row) {
        let (done, rest) = texels.split_at_mut(start);
        let up_row = done
            .len()
            .checked_sub(row)
            .map_or(&zeros[..], |s| &done[s..]);
        let (mut left, mut corner) = ([0u8; N], [0u8; N]);
        for (texel, up) in rest[..row].chunks_exact_mut(N).zip(up_row.chunks_exact(N)) {
            for c in 0..N {
                let guess = match kind {
                    LEFT => left[c],
                    UP => up[c],
                    _ => paeth(left[c], up[c], corner[c]),
                };
                texel[c] = texel[c].wrapping_add(guess);
                (left[c], corner[c]) = (texel[c], up[c]);
            }
        }
    }
    Ok(())
}
