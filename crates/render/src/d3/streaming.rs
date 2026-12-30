//! Loads the finer parts of streamed models as cameras need them, into a fixed amount of graphics memory.
//!
//! Every camera first says which pages it needs, and `Pages` chooses. What is not there is drawn coarser.

use super::cuts::Detail;
use super::models::{CachedSubmesh3d, LodView};
use super::pieces::is_blended;
use super::{Renderer3d, model_and_normal};
use crate::gpu::Gpu;
use assets3d::{PAGE_INDICES, PAGE_VERTEX_BYTES, Page3d, PageMesh3d, PagedPart3d};
use game::d3::{DrawItem3d, DrawList3d, Mesh3dId};
use render_core::clusters3d::{Cluster, ClusterTree};
use render_core::frame3d::{DrawKind3d, Frame3d};
use render_core::pages3d::{Load, Pages};
use render_core::view3d::Box3;
use std::ops::Range;
use wgpu::{Buffer, BufferUsages, IndexFormat};

/// The indices that a slot has room for, and the bytes that it takes with its vertices.
const SLOT_INDICES: u32 = PAGE_INDICES as u32 + 1;
const SLOT_BYTES: u64 = PAGE_VERTEX_BYTES as u64 + SLOT_INDICES as u64 * 4;
/// How many slots share their buffers.
const BLOCK: u32 = 32;
/// How many indices apart two pages of a part are counted. More than a page has, so that no draw joins two.
const APART: u32 = PAGE_INDICES as u32 + 3;
/// How many pages are loaded in a frame at most.
const LOADS: usize = 4;

/// What is needed to load the pages of a part.
pub struct StreamedPart3d {
    /// The number that its pages go by.
    number: u32,
    /// Where its pages start in the pack.
    start: usize,
    pub pages: Vec<Page3d>,
    /// The page with the clusters that each group replaces.
    pub(super) group_pages: Vec<u32>,
    /// What the indices of the first page are counted from. Those of the coarse mesh come before.
    first: u32,
}

impl StreamedPart3d {
    pub(super) fn new(
        part: PagedPart3d,
        start: usize,
        coarse: u32,
    ) -> Option<(StreamedPart3d, ClusterTree)> {
        let first = coarse.checked_add(3)?;
        let last = APART.checked_mul(u32::try_from(part.pages.len()).ok()?)?;
        last.checked_add(first)?;
        let (group_pages, errors): (Vec<u32>, Vec<f32>) = (part
            .groups
            .iter()
            .map(|(g, page)| (page, f32::from_bits(g.error))))
        .unzip();
        let (mut next, mut before) = (0, None);
        let clusters = part.clusters.iter().map(|c| {
            let page = c.used_by.map(|g| group_pages[g as usize]);
            if page != before {
                next = page.map_or(0, |page| first + page * APART);
                before = page;
            }
            next += c.count;
            Cluster {
                made_by: c.made_by,
                used_by: c.used_by,
                first: next - c.count,
                count: c.count,
            }
        });
        let corners = part.clusters.iter().map(|c| c.corners);
        let boxes = corners.map(|c| Box3::around(c.map(|c| c.map(f32::from_bits))));
        let boxes = boxes.collect::<Option<_>>()?;
        let tree = ClusterTree::with_boxes(&errors, clusters.collect(), boxes)?;
        let part = StreamedPart3d {
            number: 0,
            start,
            pages: part.pages,
            group_pages,
            first,
        };
        Some((part, tree))
    }
}

struct Block {
    vertices: Buffer,
    indices: Buffer,
}

/// What a frame needed of streamed models, and what is there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StreamingStats3d {
    /// The pages that the cameras needed. More than `chosen` when the memory is too small.
    pub wanted: u32,
    /// Those that fit in the memory, and how many of them are loaded.
    pub chosen: u32,
    pub ready: u32,
    /// Also those that were needed before.
    pub loaded: u32,
    /// The graphics memory for pages.
    pub bytes: u64,
}

#[derive(Default)]
pub(super) struct Streaming {
    pages: Pages,
    /// The parts by their numbers.
    parts: Vec<(Mesh3dId, usize)>,
    blocks: Vec<Option<Block>>,
    /// How many slots there are.
    room: u32,
    ran: bool,
    /// Whether a picture waits for all that it needs and uses nothing else, so that it is always the same.
    at_once: bool,
}

impl Streaming {
    /// Which pages of a part can be drawn, by their numbers.
    pub fn there(&self, part: &StreamedPart3d) -> Vec<bool> {
        let pages = (0..part.pages.len() as u32).map(|page| [part.number, page]);
        let there = pages.map(|page| match self.at_once {
            true => self.pages.in_use(page),
            false => self.pages.slot(page).is_some(),
        });
        there.collect()
    }

    /// Puts a page into its slot. Its indices count from the start of the block.
    fn fill(&mut self, gpu: &Gpu, load: Load, page: &PageMesh3d, stride: usize) {
        let (block, slot) = (load.slot / BLOCK, load.slot % BLOCK);
        let slots = u64::from(BLOCK.min(self.room - block * BLOCK));
        let buffer = |bytes, usage| {
            gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("d3_pages"),
                size: slots * bytes,
                usage: usage | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let block = &mut self.blocks[block as usize];
        let block = block.get_or_insert_with(|| Block {
            vertices: buffer(PAGE_VERTEX_BYTES as u64, BufferUsages::VERTEX),
            indices: buffer(u64::from(SLOT_INDICES) * 4, BufferUsages::INDEX),
        });
        let from = slot * (PAGE_VERTEX_BYTES / stride) as u32;
        let indices: Vec<u32> = page.indices.iter().map(|&i| from + u32::from(i)).collect();
        let at = u64::from(slot) * PAGE_VERTEX_BYTES as u64;
        gpu.queue.write_buffer(&block.vertices, at, &page.vertices);
        let at = u64::from(slot * SLOT_INDICES) * 4;
        let indices = bytemuck::cast_slice(&indices);
        gpu.queue.write_buffer(&block.indices, at, indices);
    }

    /// Makes slots for this much memory. The last block can be smaller than the others, so all are made anew.
    fn resize(&mut self, mebibytes: u32) {
        let room = ((u64::from(mebibytes) << 20) / SLOT_BYTES) as u32;
        if room != self.room {
            self.pages.choose(0, 0);
            self.room = room;
            self.blocks.clear();
            let blocks = room.div_ceil(BLOCK) as usize;
            self.blocks.resize_with(blocks, || None);
        }
    }

    /// Gives back the memory of blocks without pages.
    fn release(&mut self) {
        for (b, block) in (0..).zip(&mut self.blocks) {
            if !self.pages.any(b * BLOCK..(b + 1) * BLOCK) {
                *block = None;
            }
        }
    }

    /// Counts frames without 3D too.
    pub fn finish_frame(&mut self) {
        if !std::mem::take(&mut self.ran) && self.pages.loaded() > 0 {
            self.pages.choose(self.room, 0);
            self.release();
        }
    }
}

impl Renderer3d {
    /// What the last frame needed of streamed models.
    pub fn streaming(&self) -> StreamingStats3d {
        let pages = &self.streaming.pages;
        let blocks = self.streaming.blocks.iter().flatten();
        let ready = pages.chosen().iter().filter(|p| pages.slot(**p).is_some());
        StreamingStats3d {
            wanted: pages.wanted() as u32,
            chosen: pages.chosen().len() as u32,
            ready: ready.count() as u32,
            loaded: pages.loaded() as u32,
            bytes: blocks.map(|b| b.vertices.size() + b.indices.size()).sum(),
        }
    }

    /// Whether every picture of streamed models waits until all that it needs is loaded, and uses nothing else that is.
    /// The same scene then always gives the same picture. For captures: it can take long.
    pub fn stream_at_once(&mut self, on: bool) {
        self.streaming.at_once = on;
    }

    /// Loads what the cameras of a frame need of streamed models. Has to come before anything of the frame is listed.
    pub(super) fn stream(
        &mut self,
        gpu: &Gpu,
        list: &DrawList3d,
        frames: &[Frame3d],
        reduced: bool,
    ) {
        self.streaming.resize(list.streaming_memory());
        for f3d in frames {
            let sight = self.sight(f3d, None);
            let camera = LodView::new(f3d, reduced).errors;
            for inst in f3d.opaque_draws.iter().chain(&f3d.transparent_draws) {
                let (mesh, only, groups) = match inst.kind {
                    DrawKind3d::Mesh { mesh, submesh } => (mesh, submesh, u64::MAX),
                    DrawKind3d::SkinnedMesh {
                        mesh, group_mask, ..
                    } => (mesh, None, group_mask),
                    _ => continue,
                };
                self.ensure_model(gpu, mesh);
                let Some(model) = self.model_cache.get_mut(mesh) else {
                    continue;
                };
                let own = match list.items()[inst.item_index as usize].2 {
                    DrawItem3d::Mesh {
                        material_override, ..
                    }
                    | DrawItem3d::SkinnedMesh {
                        material_override, ..
                    } => material_override,
                    _ => None,
                };
                let matrix = model_and_normal(inst.cam_rel_pos, inst.rot, inst.scale).0;
                for i in 0..model.submeshes.len() {
                    let group = model.submeshes[i].group;
                    let hidden = only.is_some_and(|s| usize::from(s) != i)
                        || (group < 64 && groups & (1 << group) == 0)
                        || is_blended(model, i, own);
                    let part = &mut model.submeshes[i];
                    let (Some(tree), Some(streamed), false) =
                        (&part.clusters, &mut part.streamed, hidden)
                    else {
                        continue;
                    };
                    if streamed.number == 0 {
                        self.streaming.parts.push((mesh, i));
                        streamed.number = self.streaming.parts.len() as u32;
                    }
                    let shows = |b: &Box3| sight.sees(&b.placed(&matrix));
                    let mut needs = vec![None; streamed.pages.len()];
                    tree.wants(&camera, &matrix, shows, |group, need| {
                        let page = &mut needs[streamed.group_pages[group as usize] as usize];
                        *page = (*page).max(Some(need));
                    });
                    for (page, need) in (0..).zip(needs) {
                        if let Some(need) = need {
                            self.streaming.pages.need([streamed.number, page], need);
                        }
                    }
                }
            }
        }
        self.load(gpu);
    }

    fn load(&mut self, gpu: &Gpu) {
        let streaming = &mut self.streaming;
        streaming.ran = true;
        if streaming.parts.is_empty() {
            return;
        }
        let most = if streaming.at_once { usize::MAX } else { LOADS };
        for load in streaming.pages.choose(streaming.room, most) {
            let [number, page] = load.page;
            let (mesh, i) = streaming.parts[number as usize - 1];
            let pack = mesh.pack.blobs[usize::from(mesh.index)];
            let part = self.model_cache.get(mesh).map(|m| &m.submeshes[i]);
            let read = part.and_then(|part| {
                let (streamed, stride) =
                    (part.streamed.as_ref()?, part.vertex_format.byte_stride());
                let page = &streamed.pages[page as usize];
                Some((page.read(pack, streamed.start, stride), stride))
            });
            match read {
                Some((Ok(page), stride)) => streaming.fill(gpu, load, &page, stride),
                Some((Err(e), _)) => {
                    streaming.pages.broken(load);
                    let index = mesh.index;
                    self.model_cache.say(format!("model {index} of a pack has a damaged page and is drawn coarser in some places: {e}"));
                }
                None => streaming.pages.broken(load),
            }
        }
        streaming.release();
    }

    /// Draws a part in the detail that a camera picked, wherever its triangles are.
    pub(super) fn draw_part(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        part: &CachedSubmesh3d,
        detail: Detail,
    ) {
        // The buffers that are set: those of the part, or of a block.
        let mut set = None;
        for range in self.cuts.ranges(part, detail) {
            let Some((block, range)) = self.place(part, range) else {
                continue;
            };
            if set != Some(block) {
                set = Some(block);
                let pages = block.and_then(|b| self.streaming.blocks[b].as_ref());
                let (vertices, indices, format) = match pages {
                    Some(b) => (&b.vertices, &b.indices, IndexFormat::Uint32),
                    None => (&part.vertex_buffer, &part.index_buffer, part.index_format),
                };
                pass.set_vertex_buffer(0, vertices.slice(..));
                pass.set_index_buffer(indices.slice(..), format);
            }
            pass.draw_indexed(range, 0, 0..1);
        }
    }

    /// The block, or `None` for the part's own buffers, and the place in it of some indices of a part.
    fn place(
        &self,
        part: &CachedSubmesh3d,
        range: Range<u32>,
    ) -> Option<(Option<usize>, Range<u32>)> {
        let streamed = match &part.streamed {
            Some(streamed) if range.start >= streamed.first => streamed,
            _ => return Some((None, range)),
        };
        let at = range.start - streamed.first;
        let slot = self.streaming.pages.slot([streamed.number, at / APART])?;
        let from = slot % BLOCK * SLOT_INDICES + at % APART;
        let to = from + (range.end - range.start);
        Some((Some((slot / BLOCK) as usize), from..to))
    }
}
