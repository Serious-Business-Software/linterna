use crate::d3::camera::Camera3d;
use crate::d3::nanite::{ClusterMeshId, ClusterRenderMode, DynamicClusterBlob, DynamicClusterId};
use crate::d3::sdf::SdfScene3d;
use crate::draw::{Color, Rgba, SpriteId};
use crate::prelude::*;
use alloc::sync::Arc;
use core::hash::{Hash, Hasher};
use core::sync::atomic::{AtomicU32, Ordering};
use fixed::{Affine3, Angle, Fx, QuatFx, Vec2Fx, Vec3Fx, WorldPos3};

static LAST_GPU_FRAME_US: AtomicU32 = AtomicU32::new(0);
static LAST_GPU_LIGHT_COUNT: AtomicU32 = AtomicU32::new(0);

/// Records the latest measured GPU 3D frame execution time in microseconds (called by the renderer).
pub fn record_gpu_frame_time_us(us: u32) {
    let clamped = us.clamp(1, 2_000_000);
    let prev = LAST_GPU_FRAME_US.load(Ordering::Relaxed);
    let next = if prev == 0 {
        clamped
    } else {
        // Fast-responding EMA (65% previous, 35% current) so Naive <-> ReSTIR spikes read crisply!
        ((u64::from(prev) * 65 + u64::from(clamped) * 35) / 100) as u32
    };
    LAST_GPU_FRAME_US.store(next, Ordering::Relaxed);
}

/// Resets the smoothed GPU frame-time accumulator (useful when switching lighting solvers).
pub fn reset_gpu_frame_time_ema() {
    LAST_GPU_FRAME_US.store(0, Ordering::Relaxed);
}

/// Returns the latest measured GPU 3D frame execution time in microseconds (for HUD readouts only).
pub fn last_gpu_frame_time_us() -> u32 {
    LAST_GPU_FRAME_US.load(Ordering::Relaxed)
}

/// Records the number of dynamic point lights evaluated in the latest 3D frame.
pub fn record_gpu_light_count(count: u32) {
    LAST_GPU_LIGHT_COUNT.store(count, Ordering::Relaxed);
}

/// Returns the number of dynamic point lights evaluated in the latest 3D frame.
pub fn last_gpu_light_count() -> u32 {
    LAST_GPU_LIGHT_COUNT.load(Ordering::Relaxed)
}
#[derive(Debug)]
pub struct ModelPack {
    pub blobs: &'static [&'static [u8]],
}
/// Static pack of `.lsplat` (Relightable PBR 2D/3D Gaussian Splatting) binary blobs.
#[derive(Debug)]
pub struct SplatPack {
    pub blobs: &'static [&'static [u8]],
}
#[derive(Clone, Copy)]
pub struct SplatCloudId {
    pub pack: &'static SplatPack,
    pub index: u16,
}
impl PartialEq for SplatCloudId {
    fn eq(&self, other: &Self) -> bool {
        core::ptr::eq(self.pack, other.pack) && self.index == other.index
    }
}
impl Eq for SplatCloudId {}
impl Hash for SplatCloudId {
    fn hash<H: Hasher>(&self, state: &mut H) {
        core::ptr::hash(self.pack, state);
        self.index.hash(state);
    }
}
impl core::fmt::Debug for SplatCloudId {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "SplatCloudId({})", self.index)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SplatRenderMode {
    #[default]
    Pbr,
    Unlit,
    PointCenters,
}
#[derive(Clone, Copy)]
pub struct Mesh3dId {
    pub pack: &'static ModelPack,
    pub index: u16,
}
impl PartialEq for Mesh3dId {
    fn eq(&self, other: &Self) -> bool {
        core::ptr::eq(self.pack, other.pack) && self.index == other.index
    }
}
impl Eq for Mesh3dId {}
impl Hash for Mesh3dId {
    fn hash<H: Hasher>(&self, state: &mut H) {
        core::ptr::hash(self.pack, state);
        self.index.hash(state);
    }
}
impl core::fmt::Debug for Mesh3dId {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Mesh3dId({})", self.index)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pose3d {
    pub pos: WorldPos3,
    pub rot: QuatFx,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Primitive3d {
    Box,
    Sphere,
    Capsule { half_height: Fx, radius: Fx },
    Cylinder,
    Cone,
    Ramp,
    Plane,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AlphaMode3d {
    #[default]
    Opaque,
    Mask {
        cutoff: u8,
    },
    Blend,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Shading3d {
    #[default]
    Pbr,
    Toon,
    Unlit,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Material3d {
    pub shading: Shading3d,
    pub base_color: Color,
    pub metallic: u8,
    pub roughness: u8,
    pub emissive: Rgba,
    pub emissive_strength: Fx,
    pub alpha_mode: AlphaMode3d,
    pub double_sided: bool,
}
impl Material3d {
    pub const fn pbr(base_color: Color) -> Material3d {
        Material3d {
            shading: Shading3d::Pbr,
            base_color,
            metallic: 0,
            roughness: 180,
            emissive: Rgba::new(0, 0, 0, 0),
            emissive_strength: Fx::ONE,
            alpha_mode: AlphaMode3d::Opaque,
            double_sided: false,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BillboardMode {
    #[default]
    Spherical,
    CylindricalY,
    Fixed(QuatFx),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Light3dKind {
    Directional {
        direction: Vec3Fx,
    },
    Point {
        pos: WorldPos3,
        range: Fx,
    },
    Spot {
        pos: WorldPos3,
        direction: Vec3Fx,
        range: Fx,
        inner_cone: Angle,
        outer_cone: Angle,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sky3d {
    Solid(Color),
    Gradient {
        zenith: Color,
        horizon: Color,
        nadir: Color,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fog3d {
    pub color: Color,
    pub density: Fx,
    pub start_dist: Fx,
    pub height_falloff: Fx,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tonemap3d {
    #[default]
    Agx,
    Aces,
    None,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Environment3d {
    pub sky: Sky3d,
    pub ambient_intensity: Fx,
    pub fog: Option<Fog3d>,
    pub tonemap: Tonemap3d,
}
impl Default for Environment3d {
    fn default() -> Self {
        Environment3d {
            sky: Sky3d::Solid(Color::Dim),
            ambient_intensity: Fx::ratio(1, 2),
            fog: None,
            tonemap: Tonemap3d::Agx,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DrawSlice3d {
    pub offset: u32,
    pub len: u16,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TileExtrusionSpec {
    pub revision: u64,
    pub origin: WorldPos3,
    pub cols: u16,
    pub rows: u16,
    pub cell_size: Fx,
    pub step_height: Fx,
    pub heights: Vec<u16>,
    pub materials: Vec<Material3d>,
    pub cell_materials: Vec<u16>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeightFieldSpec {
    pub revision: u64,
    pub origin: WorldPos3,
    pub cols: u16,
    pub rows: u16,
    pub cell_size: Fx,
    pub heights: Vec<Fx>,
    pub material: Material3d,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DrawItem3d {
    Primitive {
        pose: Pose3d,
        scale: Vec3Fx,
        shape: Primitive3d,
        material: Material3d,
        cast_shadows: bool,
    },
    Mesh {
        pose: Pose3d,
        scale: Vec3Fx,
        mesh: Mesh3dId,
        submesh: Option<u16>,
        material_override: Option<Material3d>,
        cast_shadows: bool,
    },
    SkinnedMesh {
        pose: Pose3d,
        scale: Vec3Fx,
        mesh: Mesh3dId,
        group_mask: u64,
        skin_pose: DrawSlice3d,
        morph_weights: DrawSlice3d,
        material_override: Option<Material3d>,
        cast_shadows: bool,
    },
    SplatCloud {
        pose: Pose3d,
        scale: Vec3Fx,
        cloud: SplatCloudId,
        skin_pose: DrawSlice3d,
        tint: Color,
        scale_mul: Fx,
        softness_mul: Fx,
        mode: SplatRenderMode,
        cast_shadows: bool,
    },
    ClusterMesh {
        pose: Pose3d,
        scale: Vec3Fx,
        mesh: ClusterMeshId,
        skin_pose: DrawSlice3d,
        tint: Color,
        pixel_error_target: Fx,
        mode: ClusterRenderMode,
        cast_shadows: bool,
    },
    /// Runtime hot-swappable `.lnan` cluster mesh backed by `DrawList3d::alloc_dynamic_cluster`.
    DynamicClusterMesh {
        pose: Pose3d,
        scale: Vec3Fx,
        mesh: DynamicClusterId,
        skin_pose: DrawSlice3d,
        tint: Color,
        pixel_error_target: Fx,
        mode: ClusterRenderMode,
        cast_shadows: bool,
    },
    Billboard {
        pos: WorldPos3,
        size: Vec2Fx,
        mode: BillboardMode,
        sprite: SpriteId,
        frame: u16,
        tint: Color,
        alpha_mode: AlphaMode3d,
        cast_shadows: bool,
    },
    TileExtrusion {
        spec: TileExtrusionSpec,
        cast_shadows: bool,
    },
    HeightField {
        spec: HeightFieldSpec,
        cast_shadows: bool,
    },
    Light {
        kind: Light3dKind,
        color: Color,
        intensity: Fx,
        shadows: bool,
    },
}
/// Dynamic many-light direct illumination solver for the deferred/neural 3D pipeline.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ManyLightMode3d {
    /// Standard forward lighting (up to 8 point lights).
    #[default]
    Off,
    /// Brute-force per-pixel evaluation of ALL dynamic lights with per-light soft screen-space shadows (`O(N)`).
    NaiveAllLights,
    /// ReSTIR DI: Reservoir-Based Spatiotemporal Importance Resampling with temporal + spatial reuse (`O(1)`).
    ReStirDi,
}

/// Real-time Neural Radiance Caching, AI Ray Reconstruction & ReSTIR DI configuration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NeuralRefine3d {
    /// Enables the lightweight MRT G-buffer pass (color, depth, normals, motion vectors)
    /// feeding the real-time neural radiance cache, ray reconstruction & ReSTIR lighting passes.
    pub enabled: bool,
    /// Horizontal split-screen slider in `[0.0, 1.0]`:
    /// pixels with `uv.x < split_x` show the raw lightweight base pass,
    /// pixels with `uv.x >= split_x` show the neural-refined lighting, bounce & micro-detail pass.
    pub split_x: Fx,
    /// Multiplier for multi-bounce neural radiance cache GI & contact ambient occlusion (default 1.0).
    pub bounce_strength: Fx,
    /// Multiplier for AI ray-reconstructed glossy reflections & micro-normal detail (default 1.0).
    pub detail_strength: Fx,
    /// Motion-vector temporal radiance cache accumulation weight in `[0.0, 0.95]` (default 0.85).
    pub temporal_weight: Fx,
    /// Diagnostic G-buffer / Neural buffer view:
    /// `0` = Split-Screen / Composite (Raw Base vs Neural Enhanced),
    /// `1` = World Normals G-Buffer,
    /// `2` = Motion Vectors G-Buffer,
    /// `3` = Reconstructed Neural Bounce & Radiance Cache Only.
    pub debug_view: u8,
    /// Dynamic many-light direct illumination solver (`Off`, `NaiveAllLights`, or `ReStirDi`).
    pub lighting_mode: ManyLightMode3d,
}

impl Default for NeuralRefine3d {
    fn default() -> Self {
        Self {
            enabled: false,
            split_x: Fx::ZERO,
            bounce_strength: Fx::ONE,
            detail_strength: Fx::ONE,
            temporal_weight: Fx::ratio(85, 100),
            debug_view: 0,
            lighting_mode: ManyLightMode3d::Off,
        }
    }
}

/// One 3D wireframe / edge-loop / collision-capsule / skeleton debug line segment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DebugLine3d {
    pub a: WorldPos3,
    pub b: WorldPos3,
    pub color: Rgba,
    /// When true, renders over occluded geometry (X-ray) for skeletal bind points & colliders.
    pub xray: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DrawList3d {
    cameras: Vec<Camera3d>,
    environment: Option<Environment3d>,
    neural_refine: Option<NeuralRefine3d>,
    sdf_scene: Option<SdfScene3d>,
    items: Vec<(u32, bool, DrawItem3d)>,
    skin_matrices: Vec<Affine3>,
    morph_weights: Vec<(u16, Fx)>,
    dynamic_clusters: Vec<DynamicClusterBlob>,
    debug_lines: Vec<DebugLine3d>,
}
impl DrawList3d {
    pub const EMPTY: DrawList3d = DrawList3d {
        cameras: Vec::new(),
        environment: None,
        neural_refine: None,
        sdf_scene: None,
        items: Vec::new(),
        skin_matrices: Vec::new(),
        morph_weights: Vec::new(),
        dynamic_clusters: Vec::new(),
        debug_lines: Vec::new(),
    };
    pub const fn new() -> DrawList3d {
        Self::EMPTY
    }
    pub fn clear(&mut self) {
        *self = Self::EMPTY;
    }
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
            && self.cameras.is_empty()
            && self.environment.is_none()
            && self.neural_refine.is_none()
            && self.sdf_scene.is_none()
            && self.skin_matrices.is_empty()
            && self.morph_weights.is_empty()
            && self.dynamic_clusters.is_empty()
            && self.debug_lines.is_empty()
    }
    pub fn set_camera(&mut self, cam: Camera3d) {
        if self.cameras.is_empty() {
            self.cameras.push(cam);
        } else {
            self.cameras[0] = cam;
        }
    }
    pub fn add_camera(&mut self, cam: Camera3d) {
        if self.cameras.len() < 4 {
            self.cameras.push(cam);
        }
    }
    pub fn cameras(&self) -> &[Camera3d] {
        &self.cameras
    }
    pub fn set_environment(&mut self, env: Environment3d) {
        self.environment = Some(env);
    }
    pub fn environment(&self) -> Environment3d {
        self.environment.unwrap_or_default()
    }
    pub fn set_neural_refine(&mut self, cfg: NeuralRefine3d) {
        self.neural_refine = Some(cfg);
    }
    pub fn neural_refine(&self) -> Option<NeuralRefine3d> {
        self.neural_refine
    }
    pub fn set_sdf_scene(&mut self, scene: SdfScene3d) {
        self.sdf_scene = Some(scene);
    }
    pub fn sdf_scene(&self) -> Option<&SdfScene3d> {
        self.sdf_scene.as_ref()
    }
    pub fn push(&mut self, id: u32, item: DrawItem3d) {
        self.items.push((id, false, item));
    }
    pub fn push_snapped(&mut self, id: u32, item: DrawItem3d) {
        self.items.push((id, true, item));
    }
    pub fn items(&self) -> &[(u32, bool, DrawItem3d)] {
        &self.items
    }
    pub fn alloc_skin_pose(&mut self, mats: &[Affine3]) -> DrawSlice3d {
        let offset = self.skin_matrices.len() as u32;
        let len = mats.len().min(usize::from(u16::MAX)) as u16;
        self.skin_matrices
            .extend_from_slice(&mats[..usize::from(len)]);
        DrawSlice3d { offset, len }
    }
    pub fn push_skin_pose(&mut self, mats: &[Affine3]) -> DrawSlice3d {
        self.alloc_skin_pose(mats)
    }
    pub fn alloc_morphs(&mut self, weights: &[(u16, Fx)]) -> DrawSlice3d {
        let offset = self.morph_weights.len() as u32;
        let len = weights.len().min(usize::from(u16::MAX)) as u16;
        self.morph_weights
            .extend_from_slice(&weights[..usize::from(len)]);
        DrawSlice3d { offset, len }
    }
    pub fn push_morph_weights(&mut self, weights: &[(u16, Fx)]) -> DrawSlice3d {
        self.alloc_morphs(weights)
    }
    pub fn skin_slice(&self, s: DrawSlice3d) -> &[Affine3] {
        let start = usize::try_from(s.offset).unwrap_or(self.skin_matrices.len());
        let end = start
            .saturating_add(usize::from(s.len))
            .min(self.skin_matrices.len());
        &self.skin_matrices[start.min(end)..end]
    }

    pub fn skin_pose(&self, s: DrawSlice3d) -> &[Affine3] {
        self.skin_slice(s)
    }
    pub fn morph_slice(&self, s: DrawSlice3d) -> &[(u16, Fx)] {
        let start = usize::try_from(s.offset).unwrap_or(self.morph_weights.len());
        let end = start
            .saturating_add(usize::from(s.len))
            .min(self.morph_weights.len());
        &self.morph_weights[start.min(end)..end]
    }
    pub fn alloc_dynamic_cluster(&mut self, key: u64, bytes: Arc<[u8]>) -> DynamicClusterId {
        let index = self.dynamic_clusters.len().min(usize::from(u16::MAX)) as u16;
        self.dynamic_clusters
            .push(DynamicClusterBlob { key, bytes });
        DynamicClusterId { index, key }
    }
    pub fn dynamic_cluster(&self, id: DynamicClusterId) -> Option<&DynamicClusterBlob> {
        self.dynamic_clusters
            .get(usize::from(id.index))
            .filter(|b| b.key == id.key)
    }
    pub fn push_debug_line(&mut self, line: DebugLine3d) {
        self.debug_lines.push(line);
    }
    pub fn debug_lines(&self) -> &[DebugLine3d] {
        &self.debug_lines
    }
}
