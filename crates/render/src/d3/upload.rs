//! Zero-copy/inflated `L3D2` GPU upload and lazy wireframe edge builder.

use super::cuts::{cluster_tree, clusters_of};
use super::models::{
    CachedMaterial3d, CachedModel3d, CachedSubmesh3d, ModelPipelines, MorphBaseVertices, gpu_buf,
    half_size, make_mat_group,
};
use super::sight::vertex_box;
use super::skin::PartMoves;
use super::streaming::StreamedPart3d;
use super::tex_decode::{compressed_info, decode_block_mip};
use crate::gpu::Gpu;
use assets3d::ClusteredPart3d;
use assets3d::l3d2::L3dView;
use assets3d::l3d2_meta::{L3d2MipSlice, L3d2SubmeshMeta, L3d2TexDesc};
use assets3d::l3d2_types::{IndexWidth, L3D2_MAGIC, MipKind, TexFormat, VertexFormatId};
use assets3d::model::ModelAsset3d;
use assets3d::verts::L3D_MAGIC;
use render_core::clusters3d::ClusterTree;
use std::borrow::Cow;
use std::collections::BTreeSet;
use wgpu::{Buffer, BufferUsages as Usages, IndexFormat, TextureFormat, TextureView};

fn tex_format_info(fmt: TexFormat) -> Option<(TextureFormat, u32)> {
    match fmt {
        TexFormat::Rgba8Srgb => Some((TextureFormat::Rgba8UnormSrgb, 4)),
        TexFormat::Rgba8 => Some((TextureFormat::Rgba8Unorm, 4)),
        TexFormat::Rg8 => Some((TextureFormat::Rg8Unorm, 2)),
        TexFormat::R8 => Some((TextureFormat::R8Unorm, 1)),
        _ => None,
    }
}

/// An uncompressed texture stored at full size only, with every smaller level made and added.
///
/// `None` for a texture that needs none, or whose bytes are not what its size says, which the upload then refuses.
pub fn with_smaller_levels(desc: &L3d2TexDesc, texd: &[u8]) -> Option<(L3d2TexDesc, Vec<u8>)> {
    let (_, bpp) = tex_format_info(desc.format)?;
    let &[base] = desc.mips.as_slice() else {
        return None;
    };
    let (mut w, mut h) = (u32::from(base.width), u32::from(base.height));
    let start = base.byte_offset as usize;
    let texels = texd.get(start..start.checked_add(base.byte_len as usize)?)?;
    let want = (w as usize * h as usize).checked_mul(bpp as usize)?;
    if texels.len() != want || w.max(h) <= 1 {
        return None;
    }
    let mut desc = desc.clone();
    desc.mips[0].byte_offset = 0;
    let mut out = texels.to_vec();
    let mut rgba: Vec<u8> = match bpp {
        1 => texels.iter().flat_map(|&v| [v, v, v, 255]).collect(),
        2 => {
            let up = |x: u8, y: u8| match desc.mip_kind {
                MipKind::Normal => {
                    let [x, y] = [x, y].map(|v| f32::from(v) / 127.5 - 1.0);
                    let z = (1.0 - x * x - y * y).max(0.0).sqrt();
                    (z * 127.5 + 128.0).min(255.0) as u8
                }
                _ => 0,
            };
            let px = texels.chunks_exact(2);
            px.flat_map(|p| [p[0], p[1], up(p[0], p[1]), 255]).collect()
        }
        _ => texels.to_vec(),
    };
    while w.max(h) > 1 {
        (w, h, rgba) = half_size(&rgba, w, h, desc.mip_kind);
        let byte_offset = u32::try_from(out.len()).ok()?;
        for p in rgba.chunks_exact(4) {
            out.extend_from_slice(&p[..bpp as usize]);
        }
        desc.mips.push(L3d2MipSlice {
            byte_offset,
            byte_len: w * h * bpp,
            width: w as u16,
            height: h as u16,
        });
    }
    Some((desc, out))
}

fn upload_premipped(gpu: &Gpu, desc: &L3d2TexDesc, texd: &[u8]) -> Option<TextureView> {
    let (base_w, base_h) = (u32::from(desc.width), u32::from(desc.height));
    let mip_count = u32::try_from(desc.mips.len()).ok()?;
    if base_w == 0 || base_h == 0 || mip_count == 0 || mip_count > base_w.max(base_h).ilog2() + 1 {
        return None;
    }
    let comp = compressed_info(desc.format);
    let (mut ew, mut eh) = (base_w, base_h);
    let (uncomp_fmt, uncomp_bpp) = match tex_format_info(desc.format) {
        Some(v) => v,
        None if comp.is_some() => (TextureFormat::Rgba8UnormSrgb, 0),
        None => return None,
    };
    for m in &desc.mips {
        let need = match comp {
            Some((bsz, _, _)) => (ew.div_ceil(4) as usize)
                .checked_mul(eh.div_ceil(4) as usize)?
                .checked_mul(bsz as usize)?,
            None => (ew as usize)
                .checked_mul(eh as usize)?
                .checked_mul(uncomp_bpp as usize)?,
        };
        let end = (m.byte_offset as usize).checked_add(need)?;
        if u32::from(m.width) != ew
            || u32::from(m.height) != eh
            || m.byte_len as usize != need
            || end > texd.len()
        {
            return None;
        }
        (ew, eh) = ((ew / 2).max(1), (eh / 2).max(1));
    }
    let ext = |width, height| wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let mk_tex = |format| {
        gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("d3_l3d2_tex"),
            size: ext(base_w, base_h),
            mip_level_count: mip_count,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        })
    };
    let use_native = comp.is_some_and(|(_, _, f)| {
        gpu.device.features().contains(f) && base_w.is_multiple_of(4) && base_h.is_multiple_of(4)
    });
    let mut tex = match comp {
        Some((_, nat_fmt, _)) if use_native => Some(mk_tex(nat_fmt)),
        Some(_) => None,
        None => Some(mk_tex(uncomp_fmt)),
    };
    for (level, m) in desc.mips.iter().enumerate() {
        let (mw, mh, s) = (
            u32::from(m.width),
            u32::from(m.height),
            m.byte_offset as usize,
        );
        let src = &texd[s..s + m.byte_len as usize];
        let (bytes_per_row, rows, copy_ext, owned) = match comp {
            Some((bsz, _, _)) if use_native => {
                let (bx, by) = (mw.div_ceil(4), mh.div_ceil(4));
                (bx * bsz, by, ext(bx * 4, by * 4), None)
            }
            Some(_) => {
                let (fmt, px) = decode_block_mip(desc.format, src, mw, mh).ok()?;
                if tex.is_none() {
                    tex = Some(mk_tex(fmt));
                }
                let bpp = fmt.block_copy_size(None)?;
                (mw * bpp, mh, ext(mw, mh), Some(px))
            }
            None => (mw * uncomp_bpp, mh, ext(mw, mh), None),
        };
        let target = tex.as_ref()?;
        let mut copy = target.as_image_copy();
        copy.mip_level = level as u32;
        let layout = wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(bytes_per_row),
            rows_per_image: Some(rows),
        };
        gpu.queue
            .write_texture(copy, owned.as_deref().unwrap_or(src), layout, copy_ext);
    }
    Some(tex?.create_view(&Default::default()))
}

fn decode_qtangent_render(q: [i16; 4]) -> ([f32; 3], [f32; 4]) {
    let qf = q.map(|c| (f32::from(c) / 32767.0).clamp(-1.0, 1.0));
    let len = qf.iter().map(|c| c * c).sum::<f32>().sqrt();
    let [x, y, z, w] = if len > 1e-12 {
        qf.map(|c| c / len)
    } else {
        [0.0, 0.0, 0.0, 1.0]
    };
    let n = [
        2.0 * (x * z + w * y),
        2.0 * (y * z - w * x),
        1.0 - 2.0 * (x * x + y * y),
    ];
    let t = [
        1.0 - 2.0 * (y * y + z * z),
        2.0 * (x * y + w * z),
        2.0 * (x * z - w * y),
    ];
    (n, [t[0], t[1], t[2], if q[3] >= 0 { 1.0 } else { -1.0 }])
}

fn decode_morph_base(
    v_slice: &[u8],
    fmt: VertexFormatId,
    vertex_count: u32,
) -> Option<MorphBaseVertices> {
    let (stride, vcount) = (fmt.byte_stride(), vertex_count as usize);
    if stride < 20 || v_slice.len() < vcount.checked_mul(stride)? {
        return None;
    }
    let (mut pos, mut normal, mut tangent) = (
        Vec::with_capacity(vcount),
        Vec::with_capacity(vcount),
        Vec::with_capacity(vcount),
    );
    let f32_at = |b: &[u8], o| f32::from_le_bytes(b[o..o + 4].try_into().expect("4B"));
    let i16_at = |b: &[u8], o| i16::from_le_bytes(b[o..o + 2].try_into().expect("2B"));
    for vi in 0..vcount {
        let v = &v_slice[vi * stride..(vi + 1) * stride];
        pos.push([f32_at(v, 0), f32_at(v, 4), f32_at(v, 8)]);
        let (n, t) =
            decode_qtangent_render([i16_at(v, 12), i16_at(v, 14), i16_at(v, 16), i16_at(v, 18)]);
        normal.push(n);
        tangent.push(t);
    }
    Some(MorphBaseVertices {
        pos,
        normal,
        tangent,
        base_bytes: v_slice.to_vec(),
    })
}

fn index_slice<'a>(
    indx: &'a [u8],
    sm: &L3d2SubmeshMeta,
    all_lods: bool,
) -> Option<(&'a [u8], u32)> {
    let Some(lod0) = sm.lods.first() else {
        return Some((&[], 0));
    };
    let stride = sm.index_width.byte_stride();
    let (off, end_elems) = if all_lods {
        let max_end = sm.lods.iter().try_fold(0usize, |m, l| {
            (l.index_offset as usize)
                .checked_add(l.index_count as usize)
                .map(|e| m.max(e))
        })?;
        (0usize, max_end)
    } else {
        (
            lod0.index_offset as usize,
            (lod0.index_offset as usize).checked_add(lod0.index_count as usize)?,
        )
    };
    let start = (sm.index_byte_offset as usize).checked_add(off.checked_mul(stride)?)?;
    let end = (sm.index_byte_offset as usize).checked_add(end_elems.checked_mul(stride)?)?;
    Some((indx.get(start..end)?, lod0.index_count))
}

/// Uploads a validated `L3D2` view directly to GPU buffers and pre-mipped textures.
///
/// Uncompressed (`Raw`) chunks upload straight from borrowed slices without copying;
/// block-compressed textures upload natively when the device supports the feature and base
/// dimensions are multiples of 4, otherwise fall back to pure-Rust decoding via `tex_decode`.
pub fn upload_l3d2_model(
    gpu: &Gpu,
    pipes: &ModelPipelines,
    view: &L3dView<'_>,
) -> Option<CachedModel3d> {
    let dev = &gpu.device;
    let (meta, vert_bytes, indx_bytes, texd_bytes) = (
        view.meta().ok()?,
        view.chunk_bytes(*b"VERT").ok()?,
        view.chunk_bytes(*b"INDX").ok()?,
        view.chunk_bytes(*b"TEXD").ok()?,
    );
    let has_morphs = meta.submeshes.iter().any(|s| !s.morph_names.is_empty());
    let mut morphs_all = if has_morphs {
        view.decode_morphs().ok()?
    } else {
        Vec::new()
    };
    if has_morphs && morphs_all.len() != meta.submeshes.len() {
        return None;
    }
    let mut tex_views = Vec::with_capacity(meta.textures.len());
    for desc in &meta.textures {
        tex_views.push(match with_smaller_levels(desc, &texd_bytes) {
            Some((desc, texels)) => upload_premipped(gpu, &desc, &texels)?,
            None => upload_premipped(gpu, desc, &texd_bytes)?,
        });
    }
    let tex_for = |idx: Option<u32>| idx.and_then(|i| tex_views.get(i as usize).cloned());
    // A damaged list leaves the materials as they are without one.
    // The decoder enforces strictly increasing material IDs. Merge in one pass.
    let mut inside = view.subsurface().unwrap_or_default().into_iter().peekable();
    let materials = meta
        .materials
        .iter()
        .enumerate()
        .map(|(i, mm)| {
            let m = &mm.mat;
            let (bc, nm, mr, ao, em) = (
                tex_for(m.base_color_tex).unwrap_or_else(|| pipes.default_white.clone()),
                tex_for(m.normal_tex).unwrap_or_else(|| pipes.default_normal.clone()),
                tex_for(m.metallic_roughness_tex).unwrap_or_else(|| pipes.default_white.clone()),
                tex_for(m.occlusion_tex).unwrap_or_else(|| pipes.default_white.clone()),
                tex_for(m.emissive_tex).unwrap_or_else(|| pipes.default_white.clone()),
            );
            let bind_group = make_mat_group(
                dev,
                &pipes.mat_layout,
                [&bc, &nm, &mr, &ao, &em],
                &pipes.sampler,
            );
            CachedMaterial3d {
                mat: m.clone(),
                bind_group,
                two_ch_normal: mm.normal_is_rg,
                two_ch_mr: mm.mr_is_rg,
                inside: inside.next_if(|s| usize::from(s.material) == i),
            }
        })
        .collect();
    let (clusters, damage) = clusters_of(view, &meta);
    let mut clusters = clusters.into_iter().peekable();
    let paged = view.pages(&meta);
    let pages = |e| format!("has damaged pages and is drawn coarse at every distance: {e}");
    let damage = damage
        .map(|e| format!("has damaged clusters and is drawn in full at every distance: {e}"))
        .or_else(|| paged.as_ref().err().map(pages));
    let paged = paged.unwrap_or_default();
    let start = paged.start;
    let mut paged = paged.parts.into_iter().peekable();
    let mut submeshes = Vec::with_capacity(meta.submeshes.len());
    for (si, sm) in meta.submeshes.iter().enumerate() {
        let v_start = sm.vertex_offset as usize;
        let v_len = (sm.vertex_count as usize).checked_mul(sm.vertex_format.byte_stride())?;
        let v_slice = vert_bytes.get(v_start..v_start.checked_add(v_len)?)?;
        let (i_slice, index_count) = index_slice(&indx_bytes, sm, true)?;
        let index_format = match sm.index_width {
            IndexWidth::U16 => IndexFormat::Uint16,
            IndexWidth::U32 => IndexFormat::Uint32,
        };
        let morph_targets = if has_morphs {
            std::mem::take(&mut morphs_all[si])
        } else {
            Vec::new()
        };
        let morph_base = if morph_targets.is_empty() {
            None
        } else {
            Some(decode_morph_base(
                v_slice,
                sm.vertex_format,
                sm.vertex_count,
            )?)
        };
        let clusters = clusters.next_if(|c| c.0 as usize == si);
        let (clusters, i_slice) = match clusters {
            Some((_, part)) => with_clusters(&part, sm, v_slice, i_slice),
            None => (None, Cow::Borrowed(i_slice)),
        };
        let streamed = paged.next_if(|p| p.0 as usize == si);
        let streamed = streamed.and_then(|p| StreamedPart3d::new(p.1, start, index_count));
        let (streamed, clusters) = match streamed {
            Some((part, tree)) => (Some(part), Some(tree)),
            None => (None, clusters),
        };
        let whole = clusters.as_ref().filter(|_| streamed.is_some());
        // The coarse mesh can lack what stands out of the full one.
        let around = whole.and_then(ClusterTree::around);
        let moves = PartMoves::new(v_slice, sm.vertex_format, &morph_targets);
        submeshes.push(CachedSubmesh3d {
            vertex_buffer: gpu_buf(dev, v_slice, Usages::VERTEX),
            index_buffer: gpu_buf(dev, &i_slice, Usages::INDEX),
            index_format,
            edge_buffer: None,
            vertex_count: sm.vertex_count,
            index_count,
            lods: sm.lods.clone(),
            center: vertex_center(v_slice, sm.vertex_format.byte_stride()),
            around: around.unwrap_or_else(|| vertex_box(v_slice, sm.vertex_format.byte_stride())),
            edge_count: 0,
            vertex_format: sm.vertex_format,
            material: sm.material,
            group: sm.group,
            bone_palette: sm.bone_palette.clone(),
            morph_base,
            morph_targets,
            moves,
            clusters,
            streamed,
        });
    }
    Some(CachedModel3d {
        damage,
        submeshes,
        materials,
    })
}

/// What picks among a part's clusters, and the indices of the full mesh with those of the simpler clusters behind them.
fn with_clusters<'a>(
    part: &ClusteredPart3d,
    sm: &L3d2SubmeshMeta,
    vertices: &[u8],
    full: &'a [u8],
) -> (Option<ClusterTree>, Cow<'a, [u8]>) {
    let mut indices: Vec<u32> = match sm.index_width {
        IndexWidth::U16 => {
            let shorts = full.chunks_exact(2);
            shorts
                .map(|b| u32::from(u16::from_le_bytes([b[0], b[1]])))
                .collect()
        }
        IndexWidth::U32 => {
            let words = full.chunks_exact(4);
            words
                .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                .collect()
        }
    };
    indices.extend(&part.simpler);
    let stride = sm.vertex_format.byte_stride();
    let Some(tree) = cluster_tree(part, vertices, stride, &indices) else {
        return (None, Cow::Borrowed(full));
    };
    let mut bytes =
        Vec::with_capacity(full.len() + part.simpler.len() * sm.index_width.byte_stride() + 4);
    bytes.extend_from_slice(full);
    for &v in &part.simpler {
        match sm.index_width {
            IndexWidth::U16 => bytes.extend_from_slice(&(v as u16).to_le_bytes()),
            IndexWidth::U32 => bytes.extend_from_slice(&v.to_le_bytes()),
        }
    }
    (Some(tree), Cow::Owned(bytes))
}

/// The average position in `verts`, the point from which the cooker measured the part's radius.
fn vertex_center(verts: &[u8], stride: usize) -> [f32; 3] {
    let (mut sum, mut n) = ([0.0f64; 3], 0.0f64);
    for v in verts.chunks_exact(stride) {
        for (s, b) in sum.iter_mut().zip(v.chunks_exact(4)) {
            *s += f64::from(f32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        }
        n += 1.0;
    }
    sum.map(|s| (s / n.max(1.0)) as f32)
}

fn read_u32_le(bytes: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(off..off + 4)?.try_into().ok()?,
    ))
}

fn edges_from_triangles(tri_indices: &[u32], vcount: u32) -> Option<Vec<u32>> {
    let mut edges = BTreeSet::new();
    for t in tri_indices.chunks_exact(3) {
        if t.iter().any(|&i| i >= vcount) {
            return None;
        }
        for [a, b] in [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]] {
            edges.insert([a.min(b), a.max(b)]);
        }
    }
    Some(
        edges
            .into_iter()
            .flat_map(IntoIterator::into_iter)
            .collect(),
    )
}

fn decode_edge_chunk(raw: &[u8], submesh_idx: usize, vcount: u32) -> Option<Vec<u32>> {
    if submesh_idx >= read_u32_le(raw, 0)? as usize {
        return None;
    }
    let mut cur = 4usize;
    for i in 0..=submesh_idx {
        let count = read_u32_le(raw, cur)? as usize;
        cur += 4;
        let end = cur.checked_add(count.checked_mul(4)?)?;
        if !count.is_multiple_of(2) || end > raw.len() {
            return None;
        }
        if i == submesh_idx {
            let mut out = Vec::with_capacity(count);
            for k in 0..count {
                let idx = read_u32_le(raw, cur + k * 4)?;
                if idx >= vcount {
                    return None;
                }
                out.push(idx);
            }
            return Some(out);
        }
        cur = end;
    }
    None
}

impl CachedSubmesh3d {
    /// Builds and caches this submesh's `Uint32` wireframe edge index buffer on demand.
    ///
    /// For `L3D2`, consumes the optional `EDGE` chunk when present or computes unique triangle
    /// edges lazily from `INDX` (`LOD0`).
    pub fn ensure_edges(
        &mut self,
        dev: &wgpu::Device,
        blob: &[u8],
        submesh_idx: usize,
    ) -> Option<(&Buffer, u32)> {
        if self.edge_buffer.is_none() {
            let edge_idx = if blob.starts_with(&L3D2_MAGIC) {
                let view = L3dView::parse(blob).ok()?;
                if view.chunk_entry(*b"EDGE").is_some() {
                    let raw = view.chunk_bytes(*b"EDGE").ok()?;
                    decode_edge_chunk(&raw, submesh_idx, self.vertex_count)?
                } else {
                    let (meta, indx) = (view.meta().ok()?, view.chunk_bytes(*b"INDX").ok()?);
                    let sm = meta.submeshes.get(submesh_idx)?;
                    let (slice, _) = index_slice(&indx, sm, false)?;
                    let tris: Vec<u32> = match sm.index_width {
                        IndexWidth::U16 => slice
                            .chunks_exact(2)
                            .map(|b| u32::from(u16::from_le_bytes([b[0], b[1]])))
                            .collect(),
                        IndexWidth::U32 => slice
                            .chunks_exact(4)
                            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                            .collect(),
                    };
                    edges_from_triangles(&tris, sm.vertex_count)?
                }
            } else if blob.starts_with(&L3D_MAGIC) {
                let model = ModelAsset3d::decode_l3d(blob).ok()?;
                let sm = model.submeshes.get(submesh_idx)?;
                edges_from_triangles(&sm.indices, sm.vertices.len() as u32)?
            } else {
                return None;
            };
            self.upload_edges(dev, &edge_idx);
        }
        self.edge_buffer.as_ref().map(|b| (b, self.edge_count))
    }

    /// The edges of these triangles, for a mesh that comes from no pack.
    pub(super) fn set_edges(&mut self, dev: &wgpu::Device, triangles: &[u32]) {
        if let Some(edges) = edges_from_triangles(triangles, self.vertex_count) {
            self.upload_edges(dev, &edges);
        }
    }

    fn upload_edges(&mut self, dev: &wgpu::Device, edges: &[u32]) {
        self.edge_count = edges.len() as u32;
        self.edge_buffer = Some(gpu_buf(dev, bytemuck::cast_slice(edges), Usages::INDEX));
    }
}
