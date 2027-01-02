//! Pure-Rust `#![no_std]` PNG and `.bits` sprite atlas page decoder with zero external dependencies.

use crate::obj::nearest;
use crate::ppu::rgb_to_bgr555;
use alloc::vec;
use alloc::vec::Vec;
use game::one_bit::BitPage;

/// An image as the console needs it: a number for each pixel, and the colour of the screen for each number. Number 0
/// is clear.
#[derive(Clone, Debug)]
pub(crate) struct Page {
    w: u16,
    pixels: Vec<u8>,
    pub colors: Vec<u16>,
    /// The last pixel's RGBA and number. Images repeat.
    last: ([u8; 4], u8),
}

impl Page {
    fn new(w: u16, h: u16) -> Page {
        Page {
            w,
            pixels: Vec::with_capacity(usize::from(w) * usize::from(h)),
            colors: vec![0],
            last: ([0; 4], 0),
        }
    }

    /// The pixels of row `y`, or none when the image does not have it.
    pub fn row(&self, y: u16) -> &[u8] {
        let w = usize::from(self.w);
        let at = usize::from(y) * w;
        self.pixels.get(at..at + w).unwrap_or(&[])
    }

    /// Adds a pixel. After 255 colours it gets the nearest of those.
    fn push(&mut self, rgba: [u8; 4]) {
        if rgba != self.last.0 {
            self.last = (rgba, self.number(rgba));
        }
        self.pixels.push(self.last.1);
    }

    fn number(&mut self, [r, g, b, a]: [u8; 4]) -> u8 {
        if a < 64 {
            return 0;
        }
        let color = rgb_to_bgr555(r, g, b);
        let known = |colors: &[u16], color| colors[1..].iter().position(|c| *c == color);
        let at = known(&self.colors, color).or_else(|| {
            if self.colors.len() < 256 {
                self.colors.push(color);
                return Some(self.colors.len() - 2);
            }
            known(&self.colors, nearest(&self.colors[1..], color))
        });
        at.map_or(0, |at| at as u8 + 1)
    }
}

/// Decodes either a `game::one_bit::BitPage` (`.bits`) or a standard non-interlaced 8-bit PNG.
pub(crate) fn decode_atlas_page(bytes: &[u8]) -> Option<Page> {
    if let Some(bits) = BitPage::read(bytes) {
        let [w, h] = bits.size();
        if w == 0 || h == 0 || w > 2048 || h > 2048 {
            return None;
        }
        let mut page = Page::new(w as u16, h as u16);
        for px in bits.rgba().chunks_exact(4) {
            page.push([px[0], px[1], px[2], px[3]]);
        }
        return Some(page);
    }
    decode_png(bytes)
}

fn decode_png(file: &[u8]) -> Option<Page> {
    let mut rest = file.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
    let (kind, ihdr) = next_chunk(&mut rest)?;
    if kind != b"IHDR" || ihdr.len() != 13 {
        return None;
    }
    let w_u32 = u32::from_be_bytes([ihdr[0], ihdr[1], ihdr[2], ihdr[3]]);
    let h_u32 = u32::from_be_bytes([ihdr[4], ihdr[5], ihdr[6], ihdr[7]]);
    if w_u32 == 0 || h_u32 == 0 || w_u32 > 2048 || h_u32 > 2048 {
        return None;
    }
    let (w, h) = (w_u32 as u16, h_u32 as u16);
    let bit_depth = ihdr[8];
    let color_type = ihdr[9];
    let compression = ihdr[10];
    let filter_method = ihdr[11];
    let interlace = ihdr[12];
    if bit_depth != 8 || compression != 0 || filter_method != 0 || interlace != 0 {
        return None;
    }
    let bpp: usize = match color_type {
        0 | 3 => 1,
        4 => 2,
        2 => 3,
        6 => 4,
        _ => return None,
    };

    let mut palette = [[0u8; 3]; 256];
    let mut alpha_pal = [255u8; 256];
    let mut has_plte = false;
    let mut idat = Vec::new();

    while let Some((chunk_type, data)) = next_chunk(&mut rest) {
        match chunk_type {
            b"PLTE" => {
                if data.len() % 3 != 0 || data.len() > 768 {
                    return None;
                }
                for (i, rgb) in data.chunks_exact(3).enumerate() {
                    palette[i] = [rgb[0], rgb[1], rgb[2]];
                }
                has_plte = true;
            }
            b"tRNS" if color_type == 3 => {
                for (i, &a) in data.iter().take(256).enumerate() {
                    alpha_pal[i] = a;
                }
            }
            b"IDAT" => idat.extend_from_slice(data),
            b"IEND" => break,
            _ => {}
        }
    }
    if color_type == 3 && !has_plte {
        return None;
    }

    let stride = 1 + usize::from(w) * bpp;
    let expected = stride * usize::from(h);
    let raw = zlib_decompress(&idat, expected)?;
    if raw.len() < expected {
        return None;
    }

    let row_bytes = usize::from(w) * bpp;
    let mut prev = vec![0u8; row_bytes];
    let mut curr = vec![0u8; row_bytes];
    let mut page = Page::new(w, h);

    for row_idx in 0..usize::from(h) {
        let src = &raw[row_idx * stride..(row_idx + 1) * stride];
        let filter = src[0];
        if filter > 4 {
            return None;
        }
        curr.copy_from_slice(&src[1..]);
        // Without a filter, the row is as it is.
        let filtered = if filter == 0 { 0 } else { row_bytes };
        for i in 0..filtered {
            let left = if i >= bpp { curr[i - bpp] } else { 0 };
            let up = prev[i];
            let up_left = if i >= bpp { prev[i - bpp] } else { 0 };
            let pred = match filter {
                1 => left,
                2 => up,
                3 => ((u16::from(left) + u16::from(up)) >> 1) as u8,
                _ => paeth(left, up, up_left),
            };
            curr[i] = curr[i].wrapping_add(pred);
        }

        for x in 0..usize::from(w) {
            let px = match color_type {
                0 => {
                    let g = curr[x];
                    [g, g, g, 255]
                }
                2 => {
                    let k = x * 3;
                    [curr[k], curr[k + 1], curr[k + 2], 255]
                }
                3 => {
                    let idx = usize::from(curr[x]);
                    let [r, g, b] = palette[idx];
                    [r, g, b, alpha_pal[idx]]
                }
                4 => {
                    let k = x * 2;
                    let g = curr[k];
                    [g, g, g, curr[k + 1]]
                }
                _ => {
                    let k = x * 4;
                    [curr[k], curr[k + 1], curr[k + 2], curr[k + 3]]
                }
            };
            page.push(px);
        }
        core::mem::swap(&mut prev, &mut curr);
    }

    Some(page)
}

fn next_chunk<'a>(rest: &mut &'a [u8]) -> Option<(&'a [u8], &'a [u8])> {
    if rest.len() < 12 {
        return None;
    }
    let len = u32::from_be_bytes([rest[0], rest[1], rest[2], rest[3]]) as usize;
    let end = 8usize.checked_add(len)?;
    let next = end.checked_add(4)?;
    if rest.len() < next {
        return None;
    }
    let kind = &rest[4..8];
    let data = &rest[8..end];
    *rest = &rest[next..];
    Some((kind, data))
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let (ia, ib, ic) = (i32::from(a), i32::from(b), i32::from(c));
    let p = ia + ib - ic;
    let pa = (p - ia).abs();
    let pb = (p - ib).abs();
    let pc = (p - ic).abs();
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

struct BitReader<'a> {
    data: &'a [u8],
    byte_pos: usize,
    bit_pos: u8,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            byte_pos: 0,
            bit_pos: 0,
        }
    }

    fn read_bit(&mut self) -> Option<u32> {
        let &b = self.data.get(self.byte_pos)?;
        let bit = u32::from((b >> self.bit_pos) & 1);
        self.bit_pos += 1;
        if self.bit_pos == 8 {
            self.bit_pos = 0;
            self.byte_pos += 1;
        }
        Some(bit)
    }

    fn read_bits(&mut self, count: u8) -> Option<u32> {
        let mut val = 0u32;
        for i in 0..count {
            val |= self.read_bit()? << i;
        }
        Some(val)
    }

    fn align_byte(&mut self) {
        if self.bit_pos != 0 {
            self.bit_pos = 0;
            self.byte_pos += 1;
        }
    }

    fn read_bytes(&mut self, len: usize) -> Option<&'a [u8]> {
        self.align_byte();
        let end = self.byte_pos.checked_add(len)?;
        let slice = self.data.get(self.byte_pos..end)?;
        self.byte_pos = end;
        Some(slice)
    }
}

const MAX_BITS: usize = 15;

struct HuffTree {
    counts: [u16; MAX_BITS + 1],
    symbols: Vec<u16>,
}

impl HuffTree {
    fn build(lengths: &[u8]) -> Option<HuffTree> {
        let mut counts = [0u16; MAX_BITS + 1];
        let mut total = 0usize;
        for &len in lengths {
            if usize::from(len) > MAX_BITS {
                return None;
            }
            if len > 0 {
                counts[usize::from(len)] = counts[usize::from(len)].checked_add(1)?;
                total += 1;
            }
        }
        let mut offsets = [0usize; MAX_BITS + 1];
        let mut acc = 0usize;
        for bits in 1..=MAX_BITS {
            offsets[bits] = acc;
            acc += usize::from(counts[bits]);
        }
        let mut symbols = vec![0u16; total];
        for (sym, &len) in lengths.iter().enumerate() {
            if len > 0 {
                let b = usize::from(len);
                symbols[offsets[b]] = sym as u16;
                offsets[b] += 1;
            }
        }
        Some(HuffTree { counts, symbols })
    }

    fn decode(&self, bits: &mut BitReader<'_>) -> Option<u16> {
        let mut code: i32 = 0;
        let mut first: i32 = 0;
        let mut index: usize = 0;
        for len in 1..=MAX_BITS {
            code = (code << 1) | (bits.read_bit()? as i32);
            let count = i32::from(self.counts[len]);
            if code - first < count {
                let pos = index + (code - first) as usize;
                return self.symbols.get(pos).copied();
            }
            index += count as usize;
            first = (first + count) << 1;
        }
        None
    }
}

fn zlib_decompress(zlib: &[u8], capacity_hint: usize) -> Option<Vec<u8>> {
    if zlib.len() < 6 {
        return None;
    }
    let cmf = zlib[0];
    let flg = zlib[1];
    if (cmf & 0x0F) != 8 || ((u16::from(cmf) << 8 | u16::from(flg)) % 31) != 0 {
        return None;
    }
    let start = if (flg & 0x20) != 0 { 6 } else { 2 };
    if zlib.len() < start + 4 {
        return None;
    }
    inflate_deflate(&zlib[start..zlib.len() - 4], capacity_hint)
}

fn inflate_deflate(stream: &[u8], capacity_hint: usize) -> Option<Vec<u8>> {
    let mut bits = BitReader::new(stream);
    let mut out = Vec::with_capacity(capacity_hint);
    let max_out = capacity_hint.saturating_add(4096).max(65536);

    loop {
        let bfinal = bits.read_bit()?;
        let btype = bits.read_bits(2)?;
        match btype {
            0 => {
                let hdr = bits.read_bytes(4)?;
                let len = u16::from_le_bytes([hdr[0], hdr[1]]);
                let nlen = u16::from_le_bytes([hdr[2], hdr[3]]);
                if (len ^ nlen) != 0xFFFF {
                    return None;
                }
                let raw = bits.read_bytes(usize::from(len))?;
                if out.len().saturating_add(raw.len()) > max_out {
                    return None;
                }
                out.extend_from_slice(raw);
            }
            1 => {
                let mut lit_lens = [0u8; 288];
                lit_lens[0..144].fill(8);
                lit_lens[144..256].fill(9);
                lit_lens[256..280].fill(7);
                lit_lens[280..288].fill(8);
                let dist_lens = [5u8; 32];
                let lit_tree = HuffTree::build(&lit_lens)?;
                let dist_tree = HuffTree::build(&dist_lens)?;
                decode_huffman_block(&mut bits, &lit_tree, &dist_tree, &mut out, max_out)?;
            }
            2 => {
                let hlit = usize::from(bits.read_bits(5)? as u16 + 257);
                let hdist = usize::from(bits.read_bits(5)? as u16 + 1);
                let hclen = usize::from(bits.read_bits(4)? as u16 + 4);
                const ORDER: [usize; 19] = [
                    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
                ];
                let mut code_lens = [0u8; 19];
                for i in 0..hclen {
                    code_lens[ORDER[i]] = bits.read_bits(3)? as u8;
                }
                let code_tree = HuffTree::build(&code_lens)?;
                let total = hlit + hdist;
                let mut lengths = Vec::with_capacity(total);
                while lengths.len() < total {
                    let sym = code_tree.decode(&mut bits)?;
                    match sym {
                        0..=15 => lengths.push(sym as u8),
                        16 => {
                            let prev = *lengths.last()?;
                            let rep = usize::from(bits.read_bits(2)? as u8 + 3);
                            for _ in 0..rep {
                                if lengths.len() < total {
                                    lengths.push(prev);
                                }
                            }
                        }
                        17 => {
                            let rep = usize::from(bits.read_bits(3)? as u8 + 3);
                            for _ in 0..rep {
                                if lengths.len() < total {
                                    lengths.push(0);
                                }
                            }
                        }
                        18 => {
                            let rep = usize::from(bits.read_bits(7)? as u8 + 11);
                            for _ in 0..rep {
                                if lengths.len() < total {
                                    lengths.push(0);
                                }
                            }
                        }
                        _ => return None,
                    }
                }
                let lit_tree = HuffTree::build(&lengths[..hlit])?;
                let dist_tree = HuffTree::build(&lengths[hlit..])?;
                decode_huffman_block(&mut bits, &lit_tree, &dist_tree, &mut out, max_out)?;
            }
            _ => return None,
        }
        if bfinal == 1 {
            break;
        }
    }
    Some(out)
}

fn decode_huffman_block(
    bits: &mut BitReader<'_>,
    lit_tree: &HuffTree,
    dist_tree: &HuffTree,
    out: &mut Vec<u8>,
    max_out: usize,
) -> Option<()> {
    const LEN_BASE: [u16; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
        131, 163, 195, 227, 258,
    ];
    const LEN_EXTRA: [u8; 29] = [
        0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
    ];
    const DIST_BASE: [u16; 30] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
        2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
    ];
    const DIST_EXTRA: [u8; 30] = [
        0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12,
        13, 13,
    ];

    loop {
        let sym = lit_tree.decode(bits)?;
        if sym < 256 {
            if out.len() >= max_out {
                return None;
            }
            out.push(sym as u8);
        } else if sym == 256 {
            return Some(());
        } else {
            let l_idx = usize::from(sym - 257);
            if l_idx >= 29 {
                return None;
            }
            let length =
                usize::from(LEN_BASE[l_idx]) + (bits.read_bits(LEN_EXTRA[l_idx])? as usize);
            let d_sym = usize::from(dist_tree.decode(bits)?);
            if d_sym >= 30 {
                return None;
            }
            let dist =
                usize::from(DIST_BASE[d_sym]) + (bits.read_bits(DIST_EXTRA[d_sym])? as usize);
            if dist == 0 || dist > out.len() || out.len().saturating_add(length) > max_out {
                return None;
            }
            let start = out.len() - dist;
            // The copy can be longer than what is there, and then goes on with its own start.
            let end = out.len() + length;
            while out.len() < end {
                let part = (end - out.len()).min(out.len() - start);
                out.extend_from_within(start..start + part);
            }
        }
    }
}
