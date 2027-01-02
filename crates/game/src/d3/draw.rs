use crate::d3::camera::Camera3d;
use crate::d3::field::{Blob3, Field3, FieldLook3d, FieldPreview3};
use crate::d3::generated::GeneratedMesh3d;
use crate::d3::particles::ParticleCloud3d;
use crate::d3::rigged::RiggedMesh3d;
use crate::d3::splats::{SplatCloud3dId, SplatLight3d};
use crate::draw::{Color, Rgba, SpriteId};
use crate::prelude::*;
use core::hash::{Hash, Hasher};
use fixed::{Affine3, Angle, Fx, QuatFx, Vec2Fx, Vec3Fx, WorldPos3};
#[derive(Debug)]
pub struct ModelPack {
    pub blobs: &'static [&'static [u8]],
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
/// Optional effects for the whole 3D frame. All three are enabled by default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Effects3d {
    /// The small glow around bright colors with AgX or ACES at Full or High detail.
    pub glow: bool,
    /// Edge smoothing (FXAA) with AgX or ACES.
    pub smoothing: bool,
    /// Sky reflections on PBR surfaces. Diffuse sky lighting is controlled by the environment.
    pub sky_reflections: bool,
}
impl Effects3d {
    const ALL: Self = Self {
        glow: true,
        smoothing: true,
        sky_reflections: true,
    };
}
impl Default for Effects3d {
    fn default() -> Self {
        Self::ALL
    }
}
/// More light in a 3D scene, off until [`DrawList3d::set_lighting`]. Up to 128 point and spot lights shine in each
/// camera's view in place of 8. Surfaces within `reach` of each other can also darken the corners between them and pass
/// light on. Only what is in the picture does so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lighting3d {
    /// How much of the light from the sky near surfaces keep out, from 0 to 1.
    pub contact: Fx,
    /// How much of the light that leaves near surfaces arrives, from 0 to 1. It has their colour.
    pub bounce: Fx,
    /// How far apart surfaces can be and still do this, in units. At 0 they do not.
    pub reach: Fx,
}
impl Lighting3d {
    /// More lights, and nothing between surfaces.
    pub const LIGHTS_ONLY: Lighting3d = Lighting3d {
        contact: Fx::ZERO,
        bounce: Fx::ZERO,
        reach: Fx::ZERO,
    };
}
impl Default for Lighting3d {
    fn default() -> Self {
        Lighting3d {
            contact: Fx::ONE,
            bounce: Fx::ONE,
            reach: Fx::ONE,
        }
    }
}
/// Shadows from point and spot lights, off until [`DrawList3d::set_lamp_shadows`]. Lights with `shadows: true` cast
/// them, from things with `cast_shadows: true`.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LampShadows3d {
    /// How many lights of a camera's view cast at the same time. The level of detail can lower it.
    pub most: u8,
}
impl LampShadows3d {
    pub const fn new(most: u8) -> LampShadows3d {
        LampShadows3d { most }
    }
}
impl Default for LampShadows3d {
    fn default() -> Self {
        Self::new(8)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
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
/// The textures of one part of a packed model, without its shape and its colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PackedTextures3d {
    pub model: Mesh3dId,
    /// The part, counted from 0 as in [`DrawItem3d::Mesh`].
    pub submesh: u16,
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
    /// Any number of particles, sorted among the see-through items as one. See [`Emitter3d`](crate::d3::Emitter3d).
    Particles { cloud: ParticleCloud3d },
    /// A place or thing captured from photographs. It brings its own light: no light of the scene falls on it, and its
    /// colours are those of the photographs, times `tint`.
    SplatCloud {
        pose: Pose3d,
        scale: Vec3Fx,
        cloud: SplatCloud3dId,
        tint: Color,
        cast_shadows: bool,
    },
    /// A cloud like [`Self::SplatCloud`] that takes the light of the scene, follows a skeleton, or both. It costs more.
    LiveSplatCloud {
        pose: Pose3d,
        scale: Vec3Fx,
        cloud: SplatCloud3dId,
        tint: Color,
        /// How the lights of the scene fall on it. Without this it brings its own light.
        light: Option<SplatLight3d>,
        /// The bones that move it, from [`DrawList3d::alloc_skin_pose`]: those of the model that it was packed with. The
        /// default is empty, and shows the cloud as it was captured.
        skin_pose: DrawSlice3d,
        cast_shadows: bool,
    },
    /// A mesh that the game made while it runs. Light, shadows and fog fall on it as on a packed model.
    GeneratedMesh {
        pose: Pose3d,
        scale: Vec3Fx,
        mesh: GeneratedMesh3d,
        material: Material3d,
        /// Where the uvs of the mesh look up colour, shape and shine, each multiplied by that of `material`.
        textures: Option<PackedTextures3d>,
        cast_shadows: bool,
    },
    /// The same with a skeleton, in the pose of `skin_pose`, which comes from [`DrawList3d::alloc_skin_pose`]. Another mesh
    /// at any tick is another body in the same pose. Joints that the pose does not have stay where the mesh was made.
    RiggedMesh {
        pose: Pose3d,
        scale: Vec3Fx,
        mesh: RiggedMesh3d,
        skin_pose: DrawSlice3d,
        material: Material3d,
        /// As for a [`GeneratedMesh`](DrawItem3d::GeneratedMesh).
        textures: Option<PackedTextures3d>,
        cast_shadows: bool,
    },
    /// Ground that the game can dig, fill and paint while it runs. It lies where its definition put it, and an edit shows
    /// at once. Clone the field from the state: that is cheap, and only what changed since the last picture is worked
    /// out again. Keep the draw id of a field the same from one frame to the next, or all of it is worked out again.
    Field {
        field: Field3,
        look: FieldLook3d,
        cast_shadows: bool,
    },
    /// Balls and capsules that melt together, such as a slime. Its shapes move smoothly between two ticks as long as it
    /// keeps the same number of parts in the same order. When the number changes, the blob shows as it is now at once.
    ///
    /// The skin is made again in every picture in which the shapes moved, so keep them still for a blob that rests. A
    /// blob that only moves or turns keeps its skin.
    Blob {
        pose: Pose3d,
        blob: Blob3,
        /// A color for each material number of the parts, times that of `material`. Numbers past the end have the last
        /// color, and all is white without any.
        colors: Vec<Color>,
        material: Material3d,
        /// How many cells the skin has along the longest side of the blob: 32 for a creature near the camera. It has 4 to
        /// 48, whatever this says, and fewer far away when many blobs are in the list.
        cells: u8,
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
/// A line one pixel wide, for seeing what a picture does not show, such as a collider, a path or a ray. It has no light,
/// shadow or fog, and is not in the depth, normal, id and wireframe passes. See [`DrawList3d::push_debug_line`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DebugLine3d {
    pub from: WorldPos3,
    pub to: WorldPos3,
    pub color: Color,
    /// Shows through solid things instead of behind them.
    pub xray: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DrawList3d {
    linear_model_factors: bool,
    shadow_radius_texels: u8,
    cameras: Vec<Camera3d>,
    environment: Option<Environment3d>,
    effects: Effects3d,
    lighting: Option<Lighting3d>,
    lamp_shadows: Option<LampShadows3d>,
    streaming_memory: Option<u32>,
    items: Vec<(u32, bool, DrawItem3d)>,
    skin_matrices: Vec<Affine3>,
    morph_weights: Vec<(u16, Fx)>,
    debug_lines: Vec<(u32, DebugLine3d)>,
    field_previews: Vec<(FieldPreview3, Color)>,
}
impl DrawList3d {
    /// The most debug lines a list keeps.
    pub const MAX_DEBUG_LINES: usize = 1 << 18;
    /// The most triangles that the previews of a list have together.
    pub const MAX_PREVIEW_TRIANGLES: usize = 1 << 17;
    pub const EMPTY: DrawList3d = DrawList3d {
        linear_model_factors: false,
        shadow_radius_texels: 0,
        cameras: Vec::new(),
        environment: None,
        effects: Effects3d::ALL,
        lighting: None,
        lamp_shadows: None,
        streaming_memory: None,
        items: Vec::new(),
        skin_matrices: Vec::new(),
        morph_weights: Vec::new(),
        debug_lines: Vec::new(),
        field_previews: Vec::new(),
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
            && self.shadow_radius_texels == 0
            && !self.linear_model_factors
            && self.environment.is_none()
            && self.lighting.is_none()
            && self.lamp_shadows.is_none()
            && self.streaming_memory.is_none()
            && self.skin_matrices.is_empty()
            && self.morph_weights.is_empty()
            && self.debug_lines.is_empty()
            && self.field_previews.is_empty()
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
    /// Selects which built-in effects are allowed for this frame, across all its cameras.
    pub fn set_effects(&mut self, effects: Effects3d) {
        self.effects = effects;
    }
    pub fn effects(&self) -> Effects3d {
        self.effects
    }
    /// Turns on more light for this frame. Without it the scene has its first 8 point and spot lights, and surfaces do
    /// not see each other.
    pub fn set_lighting(&mut self, lighting: Lighting3d) {
        self.lighting = Some(lighting);
    }
    pub fn lighting(&self) -> Option<Lighting3d> {
        self.lighting
    }
    /// Lets point and spot lights cast shadows in this frame. For 0 lights it is the same as not asking. A scene
    /// without [`Lighting3d`] then has [`Lighting3d::LIGHTS_ONLY`].
    pub fn set_lamp_shadows(&mut self, shadows: LampShadows3d) {
        self.lamp_shadows = (shadows.most > 0).then_some(shadows);
    }
    pub fn lamp_shadows(&self) -> Option<LampShadows3d> {
        self.lamp_shadows
    }
    /// How much graphics memory the finer parts of all streamed models may take together, up to 4096 MiB. Without it, it
    /// is 64 for this frame. What does not fit is drawn coarser, and with 0 everything streamed is. Another number than
    /// in the last frame loads all of it again.
    pub fn set_streaming_memory(&mut self, mebibytes: u32) {
        self.streaming_memory = Some(mebibytes.min(4096));
    }
    pub fn streaming_memory(&self) -> u32 {
        self.streaming_memory.unwrap_or(64)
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
    /// Adds a line over the picture. Give it the draw id of the item it is about, and it moves and snaps with that item
    /// between ticks. Several lines can share an id: they are matched in order with those of the last tick, and jump to
    /// their places when their number changes. Lines past [`Self::MAX_DEBUG_LINES`] are left out.
    pub fn push_debug_line(&mut self, id: u32, line: DebugLine3d) {
        if self.debug_lines.len() < Self::MAX_DEBUG_LINES {
            self.debug_lines.push((id, line));
        }
    }
    pub fn debug_lines(&self) -> &[(u32, DebugLine3d)] {
        &self.debug_lines
    }
    /// Shows what an edit of a [`Field3`](crate::d3::Field3) would change, see-through by the alpha of `color`, over the
    /// picture: get it from [`Field3::preview`](crate::d3::Field3::preview). The sides that face the eye are hidden by
    /// what is in front of them, and the far ones show through everything at half the strength, so that a hole can be
    /// seen before it is dug. It has no light, shadow or fog, and is not in the depth, normal, id and wireframe passes.
    /// A preview that would take the list past [`Self::MAX_PREVIEW_TRIANGLES`] is left out.
    pub fn push_field_preview(&mut self, preview: FieldPreview3, color: Color) {
        let mine = self.field_previews.iter().map(|(p, _)| p.triangles.len());
        let count = mine.sum::<usize>() + preview.triangles.len();
        if !preview.triangles.is_empty() && count <= Self::MAX_PREVIEW_TRIANGLES {
            self.field_previews.push((preview, color));
        }
    }
    pub fn field_previews(&self) -> &[(FieldPreview3, Color)] {
        &self.field_previews
    }
    /// Reserves a pose directly in this list. Its matrices start at identity.
    pub fn reserve_skin_pose(&mut self, len: u16) -> (DrawSlice3d, &mut [Affine3]) {
        let start = self.skin_matrices.len();
        self.skin_matrices
            .resize(start + usize::from(len), Affine3::IDENTITY);
        (
            DrawSlice3d {
                offset: start as u32,
                len,
            },
            &mut self.skin_matrices[start..],
        )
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
}

impl DrawList3d {
    /// Use a weighted disc for directional shadows. Zero retains the four
    /// original comparisons. Positive radii cost 32 comparisons per receiver.
    /// The radius is in shadow-map texels, clamped to 16.
    pub fn set_shadow_radius_texels(&mut self, radius: u8) {
        self.shadow_radius_texels = radius.min(16);
    }

    pub fn shadow_radius_texels(&self) -> u8 {
        self.shadow_radius_texels
    }
}

impl DrawList3d {
    /// Treat packed base color and emissive factors as linear UNORM bytes,
    /// as stored by the glTF importer. Leave off for legacy sRGB assets.
    /// Explicit game material overrides always use sRGB.
    pub fn set_linear_model_factors(&mut self, enabled: bool) {
        self.linear_model_factors = enabled;
    }

    pub fn linear_model_factors(&self) -> bool {
        self.linear_model_factors
    }
}
