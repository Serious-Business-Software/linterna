//! Authentic Mattel Intellicart `.rom` container (`0xA8` header, enable/fine-address attribute tables,
//! 2K-word big-endian segments with CRC-16s) and companion `.bin` + `.cfg` emitter.

use anyhow::{Result, bail, ensure};
use std::fmt::Write as _;

/// Intellicart magic / auto-baud sync byte.
pub const ICART_MAGIC: u8 = 0xA8;
/// Words per 2K-word Intellicart memory block (`2048` 16-bit words = `4096` bytes).
pub const BLOCK_WORDS: usize = 0x0800;
/// Total 2K-word blocks across the 64K-word CP1610 address space.
pub const TOTAL_BLOCKS: usize = 32;

const ATTR_READ: u8 = 0x01;
const ATTR_WRITE: u8 = 0x02;
const ATTR_NARROW: u8 = 0x04;
const ATTR_BANKSW: u8 = 0x08;

/// Computes the standard Intellicart CRC-16 (`poly = 0x1021`, `init = 0xFFFF`, non-reflected, `xor_out = 0x0000`).
pub fn crc16_icart(bytes: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &byte in bytes {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            if (crc & 0x8000) != 0 {
                crc = (crc << 1) ^ 0x1021;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

/// One contiguous 16-bit ROM segment placed in the CP1610 address space.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RomSegment {
    pub start_addr: u16,
    pub words: Vec<u16>,
}

/// Validated Intellicart cartridge image containing 2K-aligned ROM blocks and 16-bit RAM attribute windows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RomImage {
    /// 2K-word (`0x0800`) aligned ROM blocks.
    blocks: Vec<RomSegment>,
    /// ROM page (`0..=15`) associated with each entry in `blocks` (`0` for unbanked segments).
    block_pages: Vec<u8>,
    /// Per-2K-block 4-bit Intellicart attribute nibble (`READ`, `WRITE`, `NARROW`, `BANKSW`).
    attrs: [u8; TOTAL_BLOCKS],
    /// Per-2K-block fine sub-page range (`lo_sub = fine & 0x07`, `hi_sub = (fine >> 4) & 0x07`, 256 words/sub-page).
    fine: [u8; TOTAL_BLOCKS],
}

impl RomImage {
    /// Normalizes arbitrary `segments` into non-overlapping 2K-word Intellicart blocks and marks `ram_ranges`
    /// (`(inclusive_start, inclusive_end)` aligned to 256-word sub-pages) as 16-bit Read/Write Cartridge RAM.
    pub fn from_segments(segments: Vec<RomSegment>, ram_ranges: &[(u16, u16)]) -> Result<Self> {
        let mut block_words: [Option<Vec<u16>>; TOTAL_BLOCKS] = std::array::from_fn(|_| None);
        let mut attrs = [0u8; TOTAL_BLOCKS];
        let mut fine = [0u8; TOTAL_BLOCKS];

        for seg in segments {
            if seg.words.is_empty() {
                continue;
            }
            let end = u32::from(seg.start_addr) + (seg.words.len() as u32) - 1;
            ensure!(
                end <= 0xFFFF,
                "ROM segment at ${:04X} ({} words) overflows 64K address space",
                seg.start_addr,
                seg.words.len()
            );
            for (i, &w) in seg.words.iter().enumerate() {
                let addr = seg.start_addr + (i as u16);
                let blk = (addr as usize) / BLOCK_WORDS;
                let off = (addr as usize) % BLOCK_WORDS;
                let buf = block_words[blk].get_or_insert_with(|| vec![0u16; BLOCK_WORDS]);
                buf[off] = w;
                attrs[blk] = ATTR_READ;
                fine[blk] = 0x70; // sub-pages 0..=7 active
            }
        }

        for &(start, end) in ram_ranges {
            ensure!(start <= end, "invalid RAM range ${start:04X}..=${end:04X}");
            ensure!(
                (start & 0x00FF) == 0 && (end & 0x00FF) == 0x00FF,
                "Intellicart RAM range ${start:04X}..=${end:04X} must align to 256-word sub-pages"
            );
            let first_blk = (start as usize) / BLOCK_WORDS;
            let last_blk = (end as usize) / BLOCK_WORDS;
            for blk in first_blk..=last_blk {
                ensure!(
                    block_words[blk].is_none(),
                    "Cartridge RAM ${start:04X}..=${end:04X} overlaps ROM block ${:04X}",
                    blk * BLOCK_WORDS
                );
                let blk_base = (blk * BLOCK_WORDS) as u16;
                let blk_end = blk_base + ((BLOCK_WORDS - 1) as u16);
                let sub_lo = ((start.max(blk_base) - blk_base) >> 8) as u8;
                let sub_hi = ((end.min(blk_end) - blk_base) >> 8) as u8;
                attrs[blk] = ATTR_READ | ATTR_WRITE;
                fine[blk] = (sub_hi << 4) | (sub_lo & 0x07);
            }
        }

        let mut blocks = Vec::new();
        for (blk, maybe_words) in block_words.into_iter().enumerate() {
            if let Some(words) = maybe_words {
                blocks.push(RomSegment {
                    start_addr: (blk * BLOCK_WORDS) as u16,
                    words,
                });
            }
        }
        ensure!(
            !blocks.is_empty(),
            "ROM image contains no code or data segments"
        );
        let block_pages = vec![0u8; blocks.len()];
        Ok(RomImage {
            blocks,
            block_pages,
            attrs,
            fine,
        })
    }

    /// Builds an Intellicart image from fixed unbanked ROM segments, up to 16 page-flipped `$A000..=$FFFF`
    /// 24K-word ROM pages, and 16-bit Cartridge RAM ranges.
    pub fn from_paged_segments(
        mut fixed_segments: Vec<RomSegment>,
        mut a000_pages: Vec<Vec<u16>>,
        ram_ranges: &[(u16, u16)],
    ) -> Result<Self> {
        if a000_pages.len() <= 1 {
            if let Some(words) = a000_pages.pop()
                && !words.is_empty()
            {
                fixed_segments.push(RomSegment {
                    start_addr: 0xA000,
                    words,
                });
            }
            return Self::from_segments(fixed_segments, ram_ranges);
        }
        ensure!(
            a000_pages.len() <= 16,
            "Cartridge exceeds 16 page-flipped $A000..=$FFFF ROM pages ({})",
            a000_pages.len()
        );

        let mut base = Self::from_segments(fixed_segments, ram_ranges)?;
        for (page_idx, words) in a000_pages.into_iter().enumerate() {
            if words.is_empty() {
                continue;
            }
            ensure!(
                words.len() <= 0x6000,
                "ROM page {page_idx} at $A000 exceeds 24K words ({})",
                words.len()
            );
            let num_blks = words.len().div_ceil(BLOCK_WORDS);
            for b in 0..num_blks {
                let start_word = b * BLOCK_WORDS;
                let end_word = (start_word + BLOCK_WORDS).min(words.len());
                let mut chunk = vec![0u16; BLOCK_WORDS];
                chunk[..end_word - start_word].copy_from_slice(&words[start_word..end_word]);
                let start_addr = 0xA000u16 + ((b * BLOCK_WORDS) as u16);
                let blk_idx = (start_addr as usize) / BLOCK_WORDS;
                ensure!(
                    (base.attrs[blk_idx] & ATTR_WRITE) == 0,
                    "Paged ROM at ${start_addr:04X} overlaps Cartridge RAM"
                );
                base.attrs[blk_idx] = ATTR_READ | ATTR_BANKSW;
                base.fine[blk_idx] = 0x70;
                base.blocks.push(RomSegment {
                    start_addr,
                    words: chunk,
                });
                base.block_pages.push(page_idx as u8);
            }
        }
        ensure!(
            base.blocks.len() <= usize::from(u8::MAX),
            "Intellicart .rom exceeds 255 2K-word segments ({})",
            base.blocks.len()
        );
        Ok(base)
    }

    pub fn segments(&self) -> &[RomSegment] {
        &self.blocks
    }

    pub fn block_page(&self, index: usize) -> u8 {
        self.block_pages.get(index).copied().unwrap_or(0)
    }

    /// Whether `addr` is mapped as readable in the Intellicart attribute + fine-address tables.
    pub fn is_readable(&self, addr: u16) -> bool {
        self.has_attr(addr, ATTR_READ)
    }

    /// Whether `addr` is mapped as 16-bit writable Cartridge RAM.
    pub fn is_writable_16bit(&self, addr: u16) -> bool {
        self.has_attr(addr, ATTR_WRITE) && !self.has_attr(addr, ATTR_NARROW)
    }

    fn has_attr(&self, addr: u16, mask: u8) -> bool {
        let blk = (addr as usize) / BLOCK_WORDS;
        if (self.attrs[blk] & mask) == 0 {
            return false;
        }
        let sub = ((addr as usize) % BLOCK_WORDS) >> 8;
        let lo = usize::from(self.fine[blk] & 0x07);
        let hi = usize::from((self.fine[blk] >> 4) & 0x07);
        sub >= lo && sub <= hi
    }

    /// Encodes this cartridge image into the self-contained Intellicart `.rom` binary format.
    pub fn encode_icart(&self) -> Vec<u8> {
        let count = self.blocks.len() as u8;
        let mut out = Vec::with_capacity(53 + self.blocks.len() * (2 + BLOCK_WORDS * 2 + 2));

        // 3-byte sync & segment count header
        out.push(ICART_MAGIC);
        out.push(count);
        out.push(count ^ 0xFF);

        // 16-byte Enable/Attribute table (2 x 4-bit 2K-block nibbles per byte)
        for pair in 0..16 {
            let lo = self.attrs[pair * 2] & 0x0F;
            let hi = (self.attrs[pair * 2 + 1] & 0x0F) << 4;
            out.push(lo | hi);
        }

        // 32-byte Fine-Address table
        out.extend_from_slice(&self.fine);

        // 2-byte Header CRC-16 over bytes 0..51
        let hdr_crc = crc16_icart(&out[0..51]);
        out.extend_from_slice(&hdr_crc.to_be_bytes());
        debug_assert_eq!(out.len(), 53);

        // N 2K-word Segment blocks + per-segment CRC-16
        for seg in &self.blocks {
            let seg_start = out.len();
            let lo_page = (seg.start_addr >> 8) as u8;
            let hi_page = ((seg.start_addr + ((BLOCK_WORDS - 1) as u16)) >> 8) as u8;
            out.push(lo_page);
            out.push(hi_page);
            for i in 0..BLOCK_WORDS {
                let w = seg.words.get(i).copied().unwrap_or(0);
                out.extend_from_slice(&w.to_be_bytes());
            }
            let seg_crc = crc16_icart(&out[seg_start..]);
            out.extend_from_slice(&seg_crc.to_be_bytes());
        }
        out
    }

    /// Parses and validates an Intellicart `.rom` image, checking header magic, count complement, and all CRC-16s.
    pub fn decode_icart(bytes: &[u8]) -> Result<Self> {
        ensure!(
            bytes.len() >= 53,
            "Intellicart .rom truncated ({} bytes < 53-byte header)",
            bytes.len()
        );
        ensure!(
            bytes[0] == ICART_MAGIC,
            "invalid Intellicart .rom magic byte 0x{:02X} (expected 0xA8)",
            bytes[0]
        );
        let count = bytes[1];
        ensure!(
            (count ^ bytes[2]) == 0xFF,
            "Intellicart .rom segment count complement mismatch (0x{:02X} vs 0x{:02X})",
            count,
            bytes[2]
        );
        let expected_hdr_crc = u16::from_be_bytes([bytes[51], bytes[52]]);
        let actual_hdr_crc = crc16_icart(&bytes[0..51]);
        ensure!(
            expected_hdr_crc == actual_hdr_crc,
            "CRC-16 error in Intellicart enable/fine-address tables (expected 0x{expected_hdr_crc:04X}, got 0x{actual_hdr_crc:04X})"
        );

        let mut attrs = [0u8; TOTAL_BLOCKS];
        for pair in 0..16 {
            let b = bytes[3 + pair];
            attrs[pair * 2] = b & 0x0F;
            attrs[pair * 2 + 1] = (b >> 4) & 0x0F;
        }
        let mut fine = [0u8; TOTAL_BLOCKS];
        fine.copy_from_slice(&bytes[19..51]);
        for (blk, &f) in fine.iter().enumerate() {
            if attrs[blk] != 0 {
                let lo = f & 0x07;
                let hi = (f >> 4) & 0x07;
                ensure!(
                    lo <= hi,
                    "bad Intellicart fine-address range 0x{f:02X} in block {blk}"
                );
            }
        }

        let mut cursor = 53usize;
        let mut blocks = Vec::with_capacity(usize::from(count));
        let mut block_pages = Vec::with_capacity(usize::from(count));
        let mut seen_per_blk = [0u8; TOTAL_BLOCKS];
        for idx in 0..usize::from(count) {
            ensure!(
                cursor + 2 <= bytes.len(),
                "truncated segment {idx} header in Intellicart .rom"
            );
            let seg_start = cursor;
            let lo_page = bytes[cursor];
            let hi_page = bytes[cursor + 1];
            if hi_page < lo_page {
                bail!("invalid segment {idx} page range 0x{lo_page:02X}..0x{hi_page:02X}");
            }
            let word_count = (usize::from(hi_page) - usize::from(lo_page) + 1) * 256;
            let payload_bytes = word_count * 2;
            ensure!(
                cursor + 2 + payload_bytes + 2 <= bytes.len(),
                "truncated segment {idx} payload in Intellicart .rom"
            );
            let data_slice = &bytes[cursor + 2..cursor + 2 + payload_bytes];
            let expected_crc = u16::from_be_bytes([
                bytes[cursor + 2 + payload_bytes],
                bytes[cursor + 2 + payload_bytes + 1],
            ]);
            let actual_crc = crc16_icart(&bytes[seg_start..cursor + 2 + payload_bytes]);
            ensure!(
                expected_crc == actual_crc,
                "CRC-16 error in ROM segment {idx} (expected 0x{expected_crc:04X}, got 0x{actual_crc:04X})"
            );
            let mut words = Vec::with_capacity(word_count);
            for pair in data_slice.chunks_exact(2) {
                words.push(u16::from_be_bytes([pair[0], pair[1]]));
            }
            let start_addr = u16::from(lo_page) << 8;
            let blk = (start_addr as usize) / BLOCK_WORDS;
            let page = seen_per_blk[blk];
            seen_per_blk[blk] = seen_per_blk[blk].saturating_add(1);
            blocks.push(RomSegment { start_addr, words });
            block_pages.push(page);
            cursor += 2 + payload_bytes + 2;
        }
        Ok(RomImage {
            blocks,
            block_pages,
            attrs,
            fine,
        })
    }

    /// Emits raw big-endian `.bin` words and a `jzIntv`-compatible `.cfg` `[mapping]` + `[memattr]` file.
    pub fn encode_bin_and_cfg(&self) -> (Vec<u8>, String) {
        let mut bin = Vec::new();
        let mut cfg = String::from("[mapping]\n");
        let mut file_word_offset: usize = 0;

        for (idx, seg) in self.blocks.iter().enumerate() {
            let len = seg.words.len();
            let file_end = file_word_offset + len - 1;
            let blk = (seg.start_addr as usize) / BLOCK_WORDS;
            if (self.attrs[blk] & ATTR_BANKSW) != 0 {
                let page = self.block_page(idx);
                let _ = writeln!(
                    cfg,
                    "${file_word_offset:04X} - ${file_end:04X} = ${:04X} PAGE {page}",
                    seg.start_addr
                );
            } else {
                let _ = writeln!(
                    cfg,
                    "${file_word_offset:04X} - ${file_end:04X} = ${:04X}",
                    seg.start_addr
                );
            }
            for &w in &seg.words {
                bin.extend_from_slice(&w.to_be_bytes());
            }
            file_word_offset += len;
        }

        let mut wrote_memattr = false;
        for blk in 0..TOTAL_BLOCKS {
            if (self.attrs[blk] & ATTR_WRITE) != 0 {
                if !wrote_memattr {
                    cfg.push_str("\n[memattr]\n");
                    wrote_memattr = true;
                }
                let base = (blk * BLOCK_WORDS) as u16;
                let lo = u16::from(self.fine[blk] & 0x07) * 256;
                let hi = u16::from((self.fine[blk] >> 4) & 0x07) * 256 + 0x00FF;
                let width = if (self.attrs[blk] & ATTR_NARROW) != 0 {
                    8
                } else {
                    16
                };
                let _ = writeln!(cfg, "${:04X} - ${:04X} = RAM {width}", base + lo, base + hi);
            }
        }
        (bin, cfg)
    }
}
