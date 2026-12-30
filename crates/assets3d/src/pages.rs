//! A mesh in clusters that is loaded piece by piece: a coarse mesh that is always there, and pages with everything finer.
//!
//! A page holds all the clusters that a few groups replace, with their own copy of the vertices. A group is never split,
//! since either all of its clusters are drawn or none.

use crate::clusters::ClusterGroup3d;
use crate::l3d::Enc;
use crate::l3d_dec::Dec;
use crate::l3d2::{L3dView, crc32_ieee, inflate_exact};
use crate::l3d2_meta::{L3d2Meta, L3d2SubmeshMeta, ensure};
use crate::{Asset3dError, Asset3dError::InvalidL3d, VertexFormatId};
use std::ops::Range;

/// The most bytes of vertices in a page: those of eight clusters of 128 triangles that share no vertex.
pub const PAGE_VERTEX_BYTES: usize = 122_880;
/// The most indices in a page.
pub const PAGE_INDICES: usize = 16_383;

/// Triangles of a part that are drawn together, and are in one of its pages or in its coarse mesh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PagedCluster3d {
    /// The group that was made simpler into this cluster, or `None` for a piece of the full mesh.
    pub made_by: Option<u32>,
    /// The group that this cluster was made simpler with, or `None` when it is in the coarse mesh.
    pub used_by: Option<u32>,
    /// How many indices it has. They follow those of the cluster before it, from 0 in each page.
    pub count: u32,
    /// Two opposite corners of the box around it, as the bits of `f32`s.
    pub corners: [[u32; 3]; 2],
}

/// Where a page is and what is in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Page3d {
    /// Its place among the bytes of all pages, and how many it takes there.
    pub first: u32,
    pub stored: u32,
    pub vertices: u32,
    pub indices: u32,
    pub crc32: u32,
}

/// The pages of one part of a model.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PagedPart3d {
    /// From the smallest error to the largest, each with the page that holds the clusters it replaces.
    pub groups: Vec<(ClusterGroup3d, u32)>,
    /// Those of the coarse mesh in the order of its triangles, then those of each page.
    pub clusters: Vec<PagedCluster3d>,
    pub pages: Vec<Page3d>,
}

/// The parts of a pack that have pages.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Paged3d {
    /// Where the bytes of the pages start in the pack.
    pub start: usize,
    /// Each with its number.
    pub parts: Vec<(u32, PagedPart3d)>,
}

/// The triangles of a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageMesh3d {
    /// In the format of the part.
    pub vertices: Vec<u8>,
    pub indices: Vec<u16>,
}

/// The names of the chunk that says what is in the pages, and of the one that holds them.
pub const PAGE_LIST_TAG: [u8; 4] = *b"PDIR";
pub const PAGES_TAG: [u8; 4] = *b"PAGE";
const VERSION: u16 = 1;
/// The bytes that a part, a group, a cluster and a page take in the list.
const PART_LEN: usize = 16;
const GROUP_LEN: usize = 8;
const CLUSTER_LEN: usize = 36;
const PAGE_LEN: usize = 20;
const INFINITY: u32 = 0x7F80_0000;

/// Checks what the list says of a part, of which `all` bytes hold the pages.
fn check(part: &PagedPart3d, sm: &L3d2SubmeshMeta, all: usize) -> Result<(), Asset3dError> {
    let stride = sm.vertex_format.byte_stride();
    let rigid = stride <= VertexFormatId::StaticUv1_40.byte_stride();
    ensure(rigid && sm.morph_names.is_empty(), "pages of a moving part")?;
    let errors = part.groups.iter().map(|(g, _)| g.error);
    ensure(errors.clone().all(|e| e < INFINITY), "page error")?;
    ensure(errors.is_sorted(), "page error order")?;
    let mut left = Vec::with_capacity(part.pages.len());
    for page in &part.pages {
        let end = (page.first as usize).checked_add(page.stored as usize);
        ensure(end.is_some_and(|end| end <= all), "page bounds")?;
        let bytes = (page.vertices as usize).checked_mul(stride);
        let fits = bytes.is_some_and(|b| (1..=PAGE_VERTEX_BYTES).contains(&b));
        ensure(
            fits && page.indices as usize <= PAGE_INDICES,
            "size of a page",
        )?;
        left.push(page.indices);
    }
    let [lod] = &sm.lods[..] else {
        return Err(InvalidL3d("page levels"));
    };
    ensure(lod.index_offset == 0, "coarse mesh")?;
    let mut coarse = lod.index_count;
    let mut seen = vec![[false; 2]; part.groups.len()];
    let mut before = None;
    for c in &part.clusters {
        ensure(c.count > 0 && c.count.is_multiple_of(3), "cluster size")?;
        let numbers = c.corners.iter().flatten().all(|v| v & INFINITY != INFINITY);
        ensure(numbers, "cluster box")?;
        for (k, g) in [c.made_by, c.used_by].into_iter().enumerate() {
            if let Some(g) = g {
                let group = seen.get_mut(g as usize);
                group.ok_or(InvalidL3d("cluster group"))?[k] = true;
            }
        }
        let cycle = matches!((c.made_by, c.used_by), (Some(a), Some(b)) if a >= b);
        ensure(!cycle, "cluster cycle")?;
        let page = c.used_by.map(|g| part.groups[g as usize].1);
        ensure(before <= page, "cluster order")?;
        before = page;
        let left = match page {
            Some(page) => left.get_mut(page as usize).ok_or(InvalidL3d("page"))?,
            None => &mut coarse,
        };
        *left = left
            .checked_sub(c.count)
            .ok_or(InvalidL3d("cluster range"))?;
    }
    ensure(seen.iter().all(|g| *g == [true; 2]), "empty cluster group")?;
    let whole = coarse == 0 && left.iter().all(|&l| l == 0);
    ensure(whole, "cluster range")
}

/// The list of the pages, whose bytes are `all` long together.
pub(crate) fn enc_pages(
    meta: &L3d2Meta,
    parts: &[(u32, PagedPart3d)],
    all: usize,
) -> Result<Vec<u8>, Asset3dError> {
    let count = |n: usize| u32::try_from(n).map_err(|_| InvalidL3d("page count"));
    let rising = parts.windows(2).all(|w| w[0].0 < w[1].0);
    ensure(rising, "page part order")?;
    let mut e = Enc(Vec::new());
    e.u16(VERSION);
    e.u16(u16::try_from(parts.len()).map_err(|_| InvalidL3d("page count"))?);
    for (number, part) in parts {
        let sm = meta.submeshes.get(*number as usize);
        check(part, sm.ok_or(InvalidL3d("page part"))?, all)?;
        e.u32(*number);
        for n in [part.groups.len(), part.clusters.len(), part.pages.len()] {
            e.u32(count(n)?);
        }
        for (group, page) in &part.groups {
            e.u32(group.error);
            e.u32(*page);
        }
        for c in &part.clusters {
            // 0 is no group.
            for g in [c.made_by, c.used_by] {
                e.u32(g.map_or(0, |g| g + 1));
            }
            e.u32(c.count);
            c.corners.iter().flatten().for_each(|&v| e.u32(v));
        }
        for p in &part.pages {
            for n in [p.first, p.stored, p.vertices, p.indices, p.crc32] {
                e.u32(n);
            }
        }
    }
    Ok(e.0)
}

fn dec_part(d: &mut Dec<'_>) -> Result<PagedPart3d, Asset3dError> {
    let [groups, clusters, pages] = [d.u32()?, d.u32()?, d.u32()?].map(|n| n as usize);
    // Nothing is reserved for more than the bytes that are there can hold.
    let need = [
        (groups, GROUP_LEN),
        (clusters, CLUSTER_LEN),
        (pages, PAGE_LEN),
    ];
    let need = need.map(|(n, each)| n.saturating_mul(each));
    let need = need.into_iter().fold(0usize, usize::saturating_add);
    ensure(need <= d.0.len(), "page count")?;
    let mut part = PagedPart3d {
        groups: Vec::with_capacity(groups),
        clusters: Vec::with_capacity(clusters),
        pages: Vec::with_capacity(pages),
    };
    for _ in 0..groups {
        let error = d.u32()?;
        part.groups.push((ClusterGroup3d { error }, d.u32()?));
    }
    for _ in 0..clusters {
        let [made_by, used_by] = [d.u32()?, d.u32()?].map(|g| g.checked_sub(1));
        let count = d.u32()?;
        let mut corners = [[0; 3]; 2];
        for v in corners.iter_mut().flatten() {
            *v = d.u32()?;
        }
        part.clusters.push(PagedCluster3d {
            made_by,
            used_by,
            count,
            corners,
        });
    }
    for _ in 0..pages {
        part.pages.push(Page3d {
            first: d.u32()?,
            stored: d.u32()?,
            vertices: d.u32()?,
            indices: d.u32()?,
            crc32: d.u32()?,
        });
    }
    Ok(part)
}

impl L3dView<'_> {
    /// The parts that are loaded piece by piece. The pages themselves are not read.
    pub fn pages(&self, meta: &L3d2Meta) -> Result<Paged3d, Asset3dError> {
        let Some(pages) = self.chunk_entry(PAGES_TAG) else {
            return Ok(Paged3d::default());
        };
        let raw = self.chunk_bytes(PAGE_LIST_TAG)?;
        let mut d = Dec(&raw);
        ensure(d.u16()? == VERSION, "page version")?;
        let parts = usize::from(d.u16()?);
        ensure(parts * PART_LEN <= d.0.len(), "page count")?;
        let mut out: Vec<(u32, PagedPart3d)> = Vec::with_capacity(parts);
        for _ in 0..parts {
            let number = d.u32()?;
            let rising = out.last().is_none_or(|p| p.0 < number);
            ensure(rising, "page part order")?;
            let sm = meta.submeshes.get(number as usize);
            let part = dec_part(&mut d)?;
            let all = pages.stored_len as usize;
            check(&part, sm.ok_or(InvalidL3d("page part"))?, all)?;
            out.push((number, part));
        }
        ensure(d.0.is_empty(), "trailing")?;
        Ok(Paged3d {
            start: pages.byte_offset as usize,
            parts: out,
        })
    }
}

impl Page3d {
    /// Reads the page from a pack whose pages begin at `start`, with vertices of `stride` bytes. Only its own bytes are
    /// touched.
    pub fn read(
        &self,
        pack: &[u8],
        start: usize,
        stride: usize,
    ) -> Result<PageMesh3d, Asset3dError> {
        let at = start.checked_add(self.first as usize);
        let range = at.and_then(|at| Some(at..at.checked_add(self.stored as usize)?));
        let stored = range.and_then(|r: Range<usize>| pack.get(r));
        let stored = stored.ok_or(InvalidL3d("page bounds"))?;
        ensure(crc32_ieee(stored) == self.crc32, "page checksum")?;
        let split = (self.vertices as usize).checked_mul(stride);
        let split =
            split.filter(|&s| s <= PAGE_VERTEX_BYTES && self.indices <= PAGE_INDICES as u32);
        let split = split.ok_or(InvalidL3d("size of a page"))?;
        let mut vertices = inflate_exact(stored, split + self.indices as usize * 2)?;
        let short = |b: &[u8]| u16::from_le_bytes([b[0], b[1]]);
        let indices: Vec<u16> = vertices
            .split_off(split)
            .chunks_exact(2)
            .map(short)
            .collect();
        let inside = indices.iter().all(|&v| u32::from(v) < self.vertices);
        ensure(inside, "page vertex")?;
        Ok(PageMesh3d { vertices, indices })
    }
}
