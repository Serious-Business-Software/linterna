//! An atlas page of black, white and clear pixels, two bits each, which a one-bit renderer draws straight from the
//! program. A PNG of the same page has to be unpacked into memory first, which takes a small processor seconds.

use alloc::vec::Vec;

/// A page in this form, for [`Atlas::pages`](crate::Atlas::pages) wherever a PNG can be.
///
/// It is the eight bytes of [`BitPage::MAGIC`], the width and the height as four bytes each, the highest first, and then
/// the rows from the top. A row is eight bytes for every 32 pixels: four of the pixels that show, then four of the ones
/// that are white, the leftmost pixel in the top bit of the first. What is past the last pixel of a row is 0, and so is
/// the white of a pixel that does not show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BitPage<'a> {
    size: [u32; 2],
    rows: &'a [u8],
}

/// The bytes before the first row.
const HEAD: usize = 16;

impl<'a> BitPage<'a> {
    /// As in a PNG, a file that was sent as text or cut to seven bits is not taken for one.
    pub const MAGIC: [u8; 8] = *b"\x891BIT\r\n\x1a";

    /// The most pixels on a side.
    pub const LARGEST: u32 = 1 << 15;

    /// Whether `bytes` say they are such a page, complete or not.
    pub fn is(bytes: &[u8]) -> bool {
        bytes.starts_with(&BitPage::MAGIC)
    }

    /// The page in `bytes`, or `None` when they are something else or not all there.
    pub fn read(bytes: &'a [u8]) -> Option<BitPage<'a>> {
        let [w, h] = [8, 12].map(|at| Some(u32::from_be_bytes(*bytes.get(at..)?.first_chunk()?)));
        let size = [w?, h?];
        let rows = bytes.get(HEAD..)?;
        let fits = size.iter().all(|side| *side <= BitPage::LARGEST);
        let whole = fits && rows.len() == stride(size[0]) * size[1] as usize;
        (BitPage::is(bytes) && whole).then_some(BitPage { size, rows })
    }

    /// The bytes of a page with these pixels, four bytes of red, green, blue and alpha each, or `None` when a pixel is
    /// not black, white or clear, or they are not as many as `size` says. The colour of a clear pixel is not kept.
    pub fn pack(size: [u32; 2], rgba: &[u8]) -> Option<Vec<u8>> {
        let (pixels, over) = rgba.as_chunks::<4>();
        let [w, h] = size.map(|side| side as usize);
        let fits = size
            .iter()
            .all(|side| (1..=BitPage::LARGEST).contains(side));
        if !fits || !over.is_empty() || pixels.len() != w * h {
            return None;
        }
        let mut bytes = Vec::with_capacity(HEAD + stride(size[0]) * h);
        bytes.extend(BitPage::MAGIC);
        bytes.extend(size.iter().flat_map(|side| side.to_be_bytes()));
        for few in pixels.chunks_exact(w).flat_map(|row| row.chunks(32)) {
            let mut pair = [0u32; 2];
            for (x, pixel) in few.iter().enumerate() {
                let bit = 1 << (31 - x);
                match *pixel {
                    [_, _, _, 0] => {}
                    [0, 0, 0, 255] => pair[0] |= bit,
                    [255, 255, 255, 255] => pair = pair.map(|bits| bits | bit),
                    _ => return None,
                }
            }
            bytes.extend(pair.iter().flat_map(|bits| bits.to_be_bytes()));
        }
        Some(bytes)
    }

    /// Width and height in pixels.
    pub fn size(&self) -> [u32; 2] {
        self.size
    }

    /// The eight bytes for every 32 pixels of row `y`, or nothing past the last row.
    pub fn row(&self, y: u32) -> &'a [u8] {
        let long = stride(self.size[0]);
        let start = (y as usize).saturating_mul(long);
        let row = self.rows.get(start..).and_then(|rows| rows.get(..long));
        row.unwrap_or(&[])
    }

    /// The pixels as red, green, blue and alpha, for a renderer with colours. A clear one is all 0.
    pub fn rgba(&self) -> Vec<u8> {
        let mut rgba = Vec::with_capacity(self.size[0] as usize * self.size[1] as usize * 4);
        for y in 0..self.size[1] {
            let row = self.row(y);
            for x in 0..self.size[0] as usize {
                let bit = |half: usize| row[x / 32 * 8 + half + x % 32 / 8] >> (7 - x % 8) & 1;
                let (light, alpha) = (255 * bit(4), 255 * bit(0));
                rgba.extend([light, light, light, alpha]);
            }
        }
        rgba
    }
}

/// The bytes of a row `w` pixels wide.
fn stride(w: u32) -> usize {
    (w as usize).div_ceil(32) * 8
}
