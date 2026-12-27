//! Virtualized Micropolygon Geometry (Nanite-style Hierarchical Cluster DAG) types,
//! `.lnan` v1 binary parser, Gribb-Hartmann frustum culler, and Brian Karis stateless
//! screen-space pixel-error DAG cut evaluator.
//!
//! Shared by both `render` (GPU streaming cache & Metal/Vulkan/WebGPU rasterization)
//! and games (100% identical deterministic live triangle & culled-cluster HUD telemetry).

use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use core::hash::{Hash, Hasher};

/// Copyable handle referencing a runtime-loaded `.lnan` cluster mesh stored in `DrawList3d`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DynamicClusterId {
    pub index: u16,
    pub key: u64,
}

/// Reference-counted runtime `.lnan` binary blob for hot-swappable imported character & prop meshes.
#[derive(Clone)]
pub struct DynamicClusterBlob {
    pub key: u64,
    pub bytes: Arc<[u8]>,
}

impl PartialEq for DynamicClusterBlob {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key && Arc::ptr_eq(&self.bytes, &other.bytes)
    }
}

impl Eq for DynamicClusterBlob {}

impl core::fmt::Debug for DynamicClusterBlob {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "DynamicClusterBlob(key={}, len={})",
            self.key,
            self.bytes.len()
        )
    }
}

#[inline]
fn sqrt_f32(x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    // Fast IEEE-754 bit initial guess + 3 Newton-Raphson iterations (exact to <1 ULP, pure no_std!)
    let mut y = f32::from_bits((x.to_bits() >> 1) + 0x1fc0_0000);
    y = 0.5 * (y + x / y);
    y = 0.5 * (y + x / y);
    0.5 * (y + x / y)
}

pub const LNAN_MAGIC: &[u8; 4] = b"LNAN";
pub const LNAN_VERSION: u32 = 1;
pub const LNAN_HEADER_BYTES: usize = 32;
pub const LNAN_CLUSTER_BYTES: usize = 64;
pub const LNAN_PAGE_BYTES: usize = 16;
pub const LNAN_VERTEX_BYTES: usize = 48;
pub const LNAN_FLAG_DOUBLE_SIDED: u32 = 1 << 0;

/// Static pack of `.lnan` (Virtualized Micropolygon Cluster DAG) binary blobs.
#[derive(Debug)]
pub struct ClusterPack {
    pub blobs: &'static [&'static [u8]],
}

#[derive(Clone, Copy)]
pub struct ClusterMeshId {
    pub pack: &'static ClusterPack,
    pub index: u16,
}

impl PartialEq for ClusterMeshId {
    fn eq(&self, other: &Self) -> bool {
        core::ptr::eq(self.pack, other.pack) && self.index == other.index
    }
}

impl Eq for ClusterMeshId {}

impl Hash for ClusterMeshId {
    fn hash<H: Hasher>(&self, state: &mut H) {
        core::ptr::hash(self.pack, state);
        self.index.hash(state);
    }
}

impl core::fmt::Debug for ClusterMeshId {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "ClusterMeshId({})", self.index)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ClusterRenderMode {
    /// Full relightable GGX PBR + rest-space micro-normals + clearcoat + shadows + fog.
    #[default]
    Pbr,
    /// Debug visualizer: paints every active micropolygon cluster in a distinct deterministic random color!
    ClusterColors,
    /// Debug visualizer: color-codes active clusters by selected LOD level (0=emerald -> 3=crimson).
    LodHeatmap,
}

/// 32-byte `.lnan` v1 header.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LnanHeader {
    pub cluster_count: u32,
    pub page_count: u32,
    pub bone_count: u32,
    pub lod_count: u32,
    pub bound_radius: f32,
    pub flags: u32,
}

/// 64-byte cluster descriptor inside the always-resident CPU cluster hierarchy table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClusterDesc {
    pub center: [f32; 3],
    pub radius: f32,
    pub parent_center: [f32; 3],
    pub parent_radius: f32,
    /// Geometric simplification error of this cluster in local object-space meters.
    pub lod_error: f32,
    /// Monotonically larger error of the parent DAG group (`f32::INFINITY` for root/coarsest clusters).
    pub parent_error: f32,
    pub page_index: u32,
    pub lod_level: u32,
    pub vert_offset: u32,
    pub vert_count: u32,
    pub index_offset: u32,
    pub tri_count: u32,
}

/// 16-byte streaming page directory entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageDesc {
    pub byte_offset: u32,
    pub vert_count: u32,
    pub index_count: u32,
    pub cluster_count: u32,
}

/// Parsed CPU-resident cluster DAG metadata (streaming page payloads stay unloaded until streamed!).
#[derive(Clone, Debug)]
pub struct ClusterHierarchy {
    pub header: LnanHeader,
    pub clusters: Vec<ClusterDesc>,
    pub pages: Vec<PageDesc>,
}

/// Live frame telemetry emitted by the Karis DAG cut + dynamic page streamer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClusterCutStats {
    pub total_clusters_tested: u32,
    pub active_clusters: u32,
    pub active_triangles: u32,
    pub source_lod0_triangles: u32,
    pub frustum_culled_clusters: u32,
    pub lod_culled_clusters: u32,
    pub active_pages: u32,
    pub lod_clusters: [u32; 4],
}

impl ClusterCutStats {
    pub fn accumulate(&mut self, other: &ClusterCutStats) {
        self.total_clusters_tested = self
            .total_clusters_tested
            .saturating_add(other.total_clusters_tested);
        self.active_clusters = self.active_clusters.saturating_add(other.active_clusters);
        self.active_triangles = self.active_triangles.saturating_add(other.active_triangles);
        self.source_lod0_triangles = self
            .source_lod0_triangles
            .saturating_add(other.source_lod0_triangles);
        self.frustum_culled_clusters = self
            .frustum_culled_clusters
            .saturating_add(other.frustum_culled_clusters);
        self.lod_culled_clusters = self
            .lod_culled_clusters
            .saturating_add(other.lod_culled_clusters);
        self.active_pages = self.active_pages.saturating_add(other.active_pages);
        for i in 0..4 {
            self.lod_clusters[i] = self.lod_clusters[i].saturating_add(other.lod_clusters[i]);
        }
    }
}

fn rd_u32(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

fn rd_f32(b: &[u8], off: usize) -> f32 {
    f32::from_bits(rd_u32(b, off))
}

/// Parses ONLY the `.lnan` v1 header, cluster DAG descriptors, and streaming page directory.
/// Page vertex/index payloads remain untouched in the binary blob until streamed on demand.
pub fn parse_lnan_hierarchy(bytes: &[u8]) -> Option<ClusterHierarchy> {
    if bytes.len() < LNAN_HEADER_BYTES || &bytes[0..4] != LNAN_MAGIC {
        return None;
    }
    let version = rd_u32(bytes, 4);
    if version != LNAN_VERSION {
        return None;
    }
    let cluster_count = rd_u32(bytes, 8);
    let page_count = rd_u32(bytes, 12);
    let bone_count = rd_u32(bytes, 16);
    let lod_count = rd_u32(bytes, 20).max(1);
    let bound_radius = rd_f32(bytes, 24).max(0.1);
    let flags = rd_u32(bytes, 28);

    let clusters_bytes = (cluster_count as usize).checked_mul(LNAN_CLUSTER_BYTES)?;
    let pages_bytes = (page_count as usize).checked_mul(LNAN_PAGE_BYTES)?;
    let pages_start = LNAN_HEADER_BYTES.checked_add(clusters_bytes)?;
    let data_start = pages_start.checked_add(pages_bytes)?;
    if bytes.len() < data_start {
        return None;
    }

    let mut clusters = Vec::with_capacity(cluster_count as usize);
    for i in 0..cluster_count as usize {
        let base = LNAN_HEADER_BYTES + i * LNAN_CLUSTER_BYTES;
        clusters.push(ClusterDesc {
            center: [
                rd_f32(bytes, base),
                rd_f32(bytes, base + 4),
                rd_f32(bytes, base + 8),
            ],
            radius: rd_f32(bytes, base + 12).max(0.01),
            parent_center: [
                rd_f32(bytes, base + 16),
                rd_f32(bytes, base + 20),
                rd_f32(bytes, base + 24),
            ],
            parent_radius: rd_f32(bytes, base + 28).max(0.01),
            lod_error: rd_f32(bytes, base + 32).max(0.0),
            parent_error: rd_f32(bytes, base + 36),
            page_index: rd_u32(bytes, base + 40),
            lod_level: rd_u32(bytes, base + 44),
            vert_offset: rd_u32(bytes, base + 48),
            vert_count: rd_u32(bytes, base + 52),
            index_offset: rd_u32(bytes, base + 56),
            tri_count: rd_u32(bytes, base + 60),
        });
    }

    let mut pages = Vec::with_capacity(page_count as usize);
    for i in 0..page_count as usize {
        let base = pages_start + i * LNAN_PAGE_BYTES;
        let byte_offset = rd_u32(bytes, base);
        let vert_count = rd_u32(bytes, base + 4);
        let index_count = rd_u32(bytes, base + 8);
        let c_count = rd_u32(bytes, base + 12);
        let payload_bytes = (vert_count as usize)
            .checked_mul(LNAN_VERTEX_BYTES)?
            .checked_add((index_count as usize).checked_mul(4)?)?;
        let end = (byte_offset as usize).checked_add(payload_bytes)?;
        if end > bytes.len() {
            return None;
        }
        pages.push(PageDesc {
            byte_offset,
            vert_count,
            index_count,
            cluster_count: c_count,
        });
    }

    Some(ClusterHierarchy {
        header: LnanHeader {
            cluster_count,
            page_count,
            bone_count,
            lod_count,
            bound_radius,
            flags,
        },
        clusters,
        pages,
    })
}

/// Six normalized camera-relative world frustum planes `[nx, ny, nz, d]` (`n·p + d >= -r` is visible).
/// Extracted directly from column-major `view_proj` via Gribb-Hartmann (WebGPU/wgpu `z in [0, 1]` NDC).
pub fn extract_frustum_planes(vp: &[[f32; 4]; 4]) -> [[f32; 4]; 6] {
    let row = |r: usize| [vp[0][r], vp[1][r], vp[2][r], vp[3][r]];
    let r0 = row(0);
    let r1 = row(1);
    let r2 = row(2);
    let r3 = row(3);
    let norm = |p: [f32; 4]| {
        let len = sqrt_f32(p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).max(1e-6);
        [p[0] / len, p[1] / len, p[2] / len, p[3] / len]
    };
    let add = |a: [f32; 4], b: [f32; 4]| [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]];
    let sub = |a: [f32; 4], b: [f32; 4]| [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]];
    [
        norm(add(r3, r0)), // left
        norm(sub(r3, r0)), // right
        norm(add(r3, r1)), // bottom
        norm(sub(r3, r1)), // top
        norm(r2),          // near (z >= 0)
        norm(sub(r3, r2)), // far (z <= w)
    ]
}

#[inline]
pub fn sphere_in_frustum(planes: &[[f32; 4]; 6], center: [f32; 3], radius: f32) -> bool {
    for p in planes {
        if p[0] * center[0] + p[1] * center[1] + p[2] * center[2] + p[3] < -radius {
            return false;
        }
    }
    true
}

#[inline]
fn rot_vec_quat(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let [qx, qy, qz, qw] = q;
    let tx = 2.0 * (qy * v[2] - qz * v[1]);
    let ty = 2.0 * (qz * v[0] - qx * v[2]);
    let tz = 2.0 * (qx * v[1] - qy * v[0]);
    [
        v[0] + qw * tx + (qy * tz - qz * ty),
        v[1] + qw * ty + (qz * tx - qx * tz),
        v[2] + qw * tz + (qx * ty - qy * tx),
    ]
}

#[inline]
fn xform_point(pos: [f32; 3], rot: [f32; 4], scale: [f32; 3], local: [f32; 3]) -> [f32; 3] {
    let s = [
        local[0] * scale[0],
        local[1] * scale[1],
        local[2] * scale[2],
    ];
    let r = rot_vec_quat(rot, s);
    [pos[0] + r[0], pos[1] + r[1], pos[2] + r[2]]
}

#[inline]
fn vec3_len(v: [f32; 3]) -> f32 {
    sqrt_f32(v[0] * v[0] + v[1] * v[1] + v[2] * v[2])
}

/// Camera & instance query parameters for [`evaluate_cluster_cut`].
#[derive(Clone, Copy, Debug)]
pub struct ClusterCutQuery<'a> {
    pub cam_rel_pos: [f32; 3],
    pub rot: [f32; 4],
    pub scale: [f32; 3],
    pub frustum: &'a [[f32; 4]; 6],
    pub proj_pixels_per_rad: f32,
    pub pixel_error_target: f32,
    pub skinned: bool,
}

/// Evaluates the exact Brian Karis (UE5 Nanite) stateless parallel DAG cut for one instance.
pub fn evaluate_cluster_cut(
    hier: &ClusterHierarchy,
    q: &ClusterCutQuery<'_>,
    out_active: &mut Vec<u32>,
) -> ClusterCutStats {
    let mut stats = ClusterCutStats::default();
    let max_scale = q.scale[0]
        .abs()
        .max(q.scale[1].abs())
        .max(q.scale[2].abs())
        .max(1e-4);
    let skin_pad = if q.skinned { 1.24 } else { 1.0 };
    let target_px = q.pixel_error_target.max(0.25);

    // Coarse whole-instance frustum reject first (massive speedup for offscreen props!)
    let inst_rad = hier.header.bound_radius * max_scale * skin_pad * 1.15;
    if !sphere_in_frustum(q.frustum, q.cam_rel_pos, inst_rad) {
        stats.total_clusters_tested = hier.header.cluster_count;
        stats.frustum_culled_clusters = hier.header.cluster_count;
        for c in &hier.clusters {
            if c.lod_level == 0 {
                stats.source_lod0_triangles =
                    stats.source_lod0_triangles.saturating_add(c.tri_count);
            }
        }
        return stats;
    }

    let mut page_seen: Vec<bool> = vec![false; hier.pages.len()];

    for (ci, c) in hier.clusters.iter().enumerate() {
        stats.total_clusters_tested += 1;
        if c.lod_level == 0 {
            stats.source_lod0_triangles = stats.source_lod0_triangles.saturating_add(c.tri_count);
        }

        let wc = xform_point(q.cam_rel_pos, q.rot, q.scale, c.center);
        let wr = c.radius * max_scale * skin_pad;
        if !sphere_in_frustum(q.frustum, wc, wr) {
            stats.frustum_culled_clusters += 1;
            continue;
        }

        let self_px = if c.lod_level == 0 {
            0.0
        } else {
            let d_self = (vec3_len(wc) - wr).max(0.25);
            (c.lod_error * max_scale) * q.proj_pixels_per_rad / d_self
        };

        let parent_px = if !c.parent_error.is_finite() {
            f32::INFINITY
        } else {
            let wpc = xform_point(q.cam_rel_pos, q.rot, q.scale, c.parent_center);
            let wpr = c.parent_radius * max_scale * skin_pad;
            let d_parent = (vec3_len(wpc) - wpr).max(0.25);
            (c.parent_error * max_scale) * q.proj_pixels_per_rad / d_parent
        };

        if self_px <= target_px && parent_px > target_px {
            out_active.push(ci as u32);
            stats.active_clusters += 1;
            stats.active_triangles = stats.active_triangles.saturating_add(c.tri_count);
            let lb = (c.lod_level as usize).min(3);
            stats.lod_clusters[lb] += 1;
            if let Some(slot) = page_seen.get_mut(c.page_index as usize)
                && !*slot
            {
                *slot = true;
                stats.active_pages += 1;
            }
        } else {
            stats.lod_culled_clusters += 1;
        }
    }

    stats
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::d3::{
        DebugLine3d, DrawList3d, SdfScene3d, last_gpu_frame_time_us, last_gpu_light_count,
        record_gpu_frame_time_us, record_gpu_light_count, reset_gpu_frame_time_ema,
    };
    use crate::draw::Rgba;
    use fixed::WorldPos3;

    #[test]
    fn parse_lnan_rejects_corrupt_truncated_or_bad_version_blobs() {
        assert!(parse_lnan_hierarchy(&[]).is_none());
        assert!(parse_lnan_hierarchy(&[0u8; 16]).is_none());

        // Bad magic
        let mut bad_magic = vec![0u8; LNAN_HEADER_BYTES];
        bad_magic[0..4].copy_from_slice(b"NOPE");
        assert!(parse_lnan_hierarchy(&bad_magic).is_none());

        // Unsupported version
        let mut bad_ver = vec![0u8; LNAN_HEADER_BYTES];
        bad_ver[0..4].copy_from_slice(LNAN_MAGIC);
        bad_ver[4..8].copy_from_slice(&99u32.to_le_bytes());
        assert!(parse_lnan_hierarchy(&bad_ver).is_none());

        // Truncated cluster table
        let mut trunc = vec![0u8; LNAN_HEADER_BYTES];
        trunc[0..4].copy_from_slice(LNAN_MAGIC);
        trunc[4..8].copy_from_slice(&LNAN_VERSION.to_le_bytes());
        trunc[8..12].copy_from_slice(&2u32.to_le_bytes()); // claims 2 clusters
        trunc[12..16].copy_from_slice(&1u32.to_le_bytes()); // 1 page
        assert!(parse_lnan_hierarchy(&trunc).is_none());
    }

    #[test]
    fn draw_list_dynamic_clusters_debug_lines_sdf_and_gpu_telemetry() {
        let mut dl = DrawList3d::new();
        assert!(dl.is_empty());

        let bytes: Arc<[u8]> = Arc::from(vec![1u8, 2, 3, 4].into_boxed_slice());
        let id = dl.alloc_dynamic_cluster(42, Arc::clone(&bytes));
        assert!(!dl.is_empty());
        let blob = dl.dynamic_cluster(id).expect("dynamic cluster lookup");
        assert_eq!(blob.key, 42);
        assert_eq!(blob.bytes.as_ref(), &[1, 2, 3, 4]);
        assert!(
            dl.dynamic_cluster(DynamicClusterId {
                index: id.index,
                key: 999
            })
            .is_none()
        );

        dl.push_debug_line(DebugLine3d {
            a: WorldPos3::default(),
            b: WorldPos3::default(),
            color: Rgba::rgb(0, 255, 255),
            xray: true,
        });
        assert_eq!(dl.debug_lines().len(), 1);

        dl.set_sdf_scene(SdfScene3d {
            enabled: true,
            ..SdfScene3d::default()
        });
        assert!(dl.sdf_scene().is_some_and(|s| s.enabled));

        dl.clear();
        assert!(dl.is_empty());

        // Verify GPU frame-time EMA and light counter telemetry
        reset_gpu_frame_time_ema();
        assert_eq!(last_gpu_frame_time_us(), 0);
        record_gpu_frame_time_us(10_000);
        assert_eq!(last_gpu_frame_time_us(), 10_000);
        record_gpu_frame_time_us(20_000);
        assert_eq!(last_gpu_frame_time_us(), 13_500);
        record_gpu_light_count(72);
        assert_eq!(last_gpu_light_count(), 72);
    }

    #[test]
    fn cluster_cut_stats_accumulates_all_counters() {
        let mut a = ClusterCutStats {
            total_clusters_tested: 10,
            active_clusters: 4,
            frustum_culled_clusters: 3,
            lod_culled_clusters: 3,
            active_triangles: 400,
            source_lod0_triangles: 1200,
            active_pages: 1,
            lod_clusters: [2, 1, 1, 0],
        };
        let b = ClusterCutStats {
            total_clusters_tested: 5,
            active_clusters: 2,
            frustum_culled_clusters: 1,
            lod_culled_clusters: 2,
            active_triangles: 150,
            source_lod0_triangles: 600,
            active_pages: 1,
            lod_clusters: [0, 1, 0, 1],
        };
        a.accumulate(&b);
        assert_eq!(a.total_clusters_tested, 15);
        assert_eq!(a.active_clusters, 6);
        assert_eq!(a.frustum_culled_clusters, 4);
        assert_eq!(a.lod_culled_clusters, 5);
        assert_eq!(a.active_triangles, 550);
        assert_eq!(a.source_lod0_triangles, 1800);
        assert_eq!(a.active_pages, 2);
        assert_eq!(a.lod_clusters, [2, 2, 1, 1]);
    }
}
