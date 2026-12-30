use crate::l3d::Enc;
use crate::l3d_dec::Dec;
use crate::l3d2_rows::{decode_texture_rows, encode_texture_rows, level_count};
use crate::l3d2_types::*;
use crate::pages::PAGES_TAG;
use crate::wire::Asset3dError;
use miniz_oxide::{deflate, inflate};
use sha2::{Digest, Sha256};
use std::borrow::Cow;

const MAX_ALIGN_LOG2: u8 = 16;
const DEFLATE_LEVEL: u8 = 6;
const FLAG_DEBUG_EDGES: u16 = 1;

/// `CRC_TABLES[k][b]`: what the byte `b` does to a checksum once `k` more bytes have followed it.
static CRC_TABLES: [[u32; 256]; 8] = {
    let mut tables = [[0u32; 256]; 8];
    let mut b = 0;
    while b < 256 {
        let mut crc = b as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
            bit += 1;
        }
        tables[0][b] = crc;
        b += 1;
    }
    let mut k = 1;
    while k < 8 {
        let mut b = 0;
        while b < 256 {
            let before = tables[k - 1][b];
            tables[k][b] = (before >> 8) ^ tables[0][(before & 0xFF) as usize];
            b += 1;
        }
        k += 1;
    }
    tables
};

/// Computes the IEEE 802.3 CRC-32 checksum over `bytes`, eight at a time: every load checks whole models with it.
pub fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    let mut eights = bytes.chunks_exact(8);
    for chunk in &mut eights {
        let [a, b, c, d] = crc.to_le_bytes();
        let mixed = [
            chunk[0] ^ a,
            chunk[1] ^ b,
            chunk[2] ^ c,
            chunk[3] ^ d,
            chunk[4],
            chunk[5],
            chunk[6],
            chunk[7],
        ];
        crc = 0;
        for (i, m) in mixed.into_iter().enumerate() {
            crc ^= CRC_TABLES[7 - i][usize::from(m)];
        }
    }
    for &b in eights.remainder() {
        crc = (crc >> 8) ^ CRC_TABLES[0][usize::from(crc as u8 ^ b)];
    }
    !crc
}

fn err(msg: &'static str) -> Asset3dError {
    Asset3dError::InvalidL3d(msg)
}
fn ensure(cond: bool, msg: &'static str) -> Result<(), Asset3dError> {
    cond.then_some(()).ok_or_else(|| err(msg))
}
fn add(a: usize, b: usize) -> Result<usize, Asset3dError> {
    a.checked_add(b).ok_or_else(|| err("container overflow"))
}
fn to_u32(v: usize) -> Result<u32, Asset3dError> {
    u32::try_from(v).map_err(|_| err("container overflow"))
}

/// Inflates `stored`, which must come to exactly `want` bytes.
pub(crate) fn inflate_exact(stored: &[u8], want: usize) -> Result<Vec<u8>, Asset3dError> {
    let out =
        inflate::decompress_to_vec_with_limit(stored, want).map_err(|_| err("inflate failed"))?;
    ensure(out.len() == want, "raw length mismatch")?;
    Ok(out)
}

pub fn write_l3d2_container(
    h: &L3d2Header,
    chunks: &[L3d2ChunkSpec<'_>],
) -> Result<Vec<u8>, Asset3dError> {
    ensure(h.header_flags & !FLAG_DEBUG_EDGES == 0, "header flags")?;
    ensure(chunks.len() <= MAX_L3D2_CHUNKS, "chunk count")?;
    let dir_end = L3D2_HEADER_LEN + chunks.len() * L3D2_DIR_ENTRY_LEN;
    let (mut dir, mut body, mut sim_sha256) = (Enc(Vec::new()), Vec::new(), [0u8; 32]);
    for (idx, s) in chunks.iter().enumerate() {
        let dup = chunks[..idx].iter().any(|p| p.tag == s.tag);
        ensure(!dup, "duplicate chunk")?;
        ensure(s.align_log2 <= MAX_ALIGN_LOG2, "chunk align")?;
        ensure(s.raw.len() <= max_raw_chunk_bytes(s.tag), "raw chunk limit")?;
        if s.tag == *b"SIM0" {
            sim_sha256 = Sha256::digest(s.raw).into();
        }
        let stored = match s.codec {
            ChunkCodec::Raw => Cow::Borrowed(s.raw),
            ChunkCodec::Deflate => Cow::Owned(deflate::compress_to_vec(s.raw, DEFLATE_LEVEL)),
            ChunkCodec::DeflateRows => {
                ensure(s.tag == *b"TEXD", "rows chunk")?;
                let meta = chunks.iter().find(|c| c.tag == *b"META");
                let meta = L3dView::read_meta(meta.ok_or_else(|| err("missing chunk"))?.raw)?;
                let rows = encode_texture_rows(&meta.textures, s.raw)?;
                Cow::Owned(deflate::compress_to_vec(&rows, DEFLATE_LEVEL))
            }
        };
        let cursor = add(dir_end, body.len())?;
        let align = 1usize << s.align_log2;
        let pad = (align - (cursor % align)) % align;
        let off = add(cursor, pad)?;
        let _ = add(off, stored.len())?;
        dir.0.extend_from_slice(&s.tag);
        dir.0.extend_from_slice(&[s.codec as u8, s.align_log2]);
        dir.u16(s.flags);
        for w in [off, stored.len(), s.raw.len()] {
            dir.u32(to_u32(w)?);
        }
        dir.u32(crc32_ieee(&stored));
        dir.u64(0);
        body.resize(body.len() + pad, 0);
        body.extend_from_slice(&stored);
    }
    let total = add(add(dir_end, body.len())?, L3D2_FOOTER_LEN)?;
    let total_u32 = to_u32(total)?;
    let mut e = Enc(Vec::with_capacity(total));
    e.0.extend_from_slice(&L3D2_MAGIC);
    e.u16(L3D2_VERSION);
    e.u16(h.header_flags);
    e.0.extend_from_slice(&[h.profile as u8, chunks.len() as u8]);
    e.u16(0);
    e.u32(total_u32);
    for hash in [h.sim_fingerprint, h.render_fingerprint, sim_sha256] {
        e.0.extend_from_slice(&hash);
    }
    e.0.extend_from_slice(&[0u8; 16]);
    e.0.extend_from_slice(&dir.0);
    e.0.extend_from_slice(&body);
    e.0.extend_from_slice(&Sha256::digest(&e.0));
    Ok(e.0)
}

#[derive(Clone, Debug)]
pub struct L3dView<'a> {
    bytes: &'a [u8],
    header: L3d2Header,
    entries: Vec<ChunkEntry>,
}

impl<'a> L3dView<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, Asset3dError> {
        let min_len = L3D2_HEADER_LEN + L3D2_FOOTER_LEN;
        ensure(bytes.len() >= min_len, "truncated")?;
        let mut d = Dec(bytes);
        ensure(d.arr::<4>()? == L3D2_MAGIC, "magic")?;
        ensure(d.u16()? == L3D2_VERSION, "version")?;
        let header_flags = d.u16()?;
        ensure(header_flags & !FLAG_DEBUG_EDGES == 0, "header flags")?;
        let profile = L3d2Profile::from_u8(d.u8()?)?;
        let chunk_count = d.u8()?;
        let count = usize::from(chunk_count);
        ensure(count <= MAX_L3D2_CHUNKS, "chunk count")?;
        let reserved = d.u16()?;
        let total_byte_len = d.u32()?;
        let (sim_fingerprint, render_fingerprint, sim_sha256) = (d.arr()?, d.arr()?, d.arr()?);
        ensure(reserved == 0 && d.arr::<16>()? == [0u8; 16], "reserved")?;
        ensure(total_byte_len as usize == bytes.len(), "length")?;
        let dir_end = L3D2_HEADER_LEN + count * L3D2_DIR_ENTRY_LEN;
        let body_end = bytes.len() - L3D2_FOOTER_LEN;
        ensure(dir_end <= body_end, "directory bounds")?;
        let (mut entries, mut ranges) = (Vec::with_capacity(count), Vec::with_capacity(count));
        for _ in 0..count {
            let tag = d.arr::<4>()?;
            let dup = entries.iter().any(|p: &ChunkEntry| p.tag == tag);
            ensure(!dup, "duplicate chunk")?;
            let (codec, align_log2, flags) = (ChunkCodec::from_u8(d.u8()?)?, d.u8()?, d.u16()?);
            let (byte_offset, stored_len, raw_len, crc32) =
                (d.u32()?, d.u32()?, d.u32()?, d.u32()?);
            ensure(align_log2 <= MAX_ALIGN_LOG2, "chunk align")?;
            ensure(d.u64()? == 0, "chunk reserved")?;
            ensure(
                raw_len as usize <= max_raw_chunk_bytes(tag),
                "raw chunk limit",
            )?;
            let raw_ok = codec != ChunkCodec::Raw || raw_len == stored_len;
            ensure(raw_ok, "raw length mismatch")?;
            let off = byte_offset as usize;
            let end = add(off, stored_len as usize)?;
            ensure(off.is_multiple_of(1usize << align_log2), "chunk alignment")?;
            ensure(off >= dir_end && end <= body_end, "chunk bounds")?;
            // Pages have their own checksums, so that a pack can be opened without reading them.
            let known = tag == PAGES_TAG || crc32_ieee(&bytes[off..end]) == crc32;
            ensure(known, "crc32 mismatch")?;
            ranges.push((off, end));
            entries.push(ChunkEntry {
                tag,
                codec,
                align_log2,
                flags,
                byte_offset,
                stored_len,
                raw_len,
                crc32,
            });
        }
        ranges.sort_unstable();
        ensure(!ranges.windows(2).any(|w| w[1].0 < w[0].1), "chunk overlap")?;
        let header = L3d2Header {
            header_flags,
            profile,
            chunk_count,
            total_byte_len,
            sim_fingerprint,
            render_fingerprint,
            sim_sha256,
        };
        Ok(Self {
            bytes,
            header,
            entries,
        })
    }
    pub fn header(&self) -> &L3d2Header {
        &self.header
    }
    pub fn chunk_entry(&self, tag: [u8; 4]) -> Option<&ChunkEntry> {
        self.entries.iter().find(|e| e.tag == tag)
    }
    pub fn chunk_bytes(&self, tag: [u8; 4]) -> Result<Cow<'a, [u8]>, Asset3dError> {
        let e = self.chunk_entry(tag).ok_or_else(|| err("missing chunk"))?;
        let start = e.byte_offset as usize;
        let stored = &self.bytes[start..start + e.stored_len as usize];
        match e.codec {
            ChunkCodec::Raw => Ok(Cow::Borrowed(stored)),
            ChunkCodec::Deflate => Ok(Cow::Owned(inflate_exact(stored, e.raw_len as usize)?)),
            ChunkCodec::DeflateRows => {
                ensure(tag == *b"TEXD", "rows chunk")?;
                let textures = Self::read_meta(&self.chunk_bytes(*b"META")?)?.textures;
                let want = add(e.raw_len as usize, level_count(&textures))?;
                let rows = inflate_exact(stored, want)?;
                Ok(Cow::Owned(decode_texture_rows(&textures, rows)?))
            }
        }
    }
    pub fn verify_full_sha256(&self) -> Result<(), Asset3dError> {
        let (body, trailer) = self.bytes.split_at(self.bytes.len() - L3D2_FOOTER_LEN);
        let ok = Sha256::digest(body).as_slice() == trailer;
        ensure(ok, "sha256 mismatch")
    }
}
