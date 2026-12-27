//! Pure-Rust Signed Distance Field (SDF) scene description types for real-time GPU raymarching.
//!
//! Enables zero-triangle rendering of articulated smooth-blended characters, analytical CSG
//! environments, exact SDF soft penumbra shadows, multi-tap SDF ambient occlusion, and
//! real-time interactive environment sculpting/carving/deforming.

use crate::draw::{Color, Rgba};
use alloc::vec::Vec;
use fixed::{Fx, Vec3Fx, WorldPos3};

/// Primitive analytic distance function shape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum SdfPrimKind {
    #[default]
    Capsule = 0,
    Sphere = 1,
    Ellipsoid = 2,
    RoundBox = 3,
    Octahedron = 4,
    Torus = 5,
    Cone = 6,
}

/// CSG boolean combination operator.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum SdfBoolOp {
    /// Polynomial smooth minimum (`smin`) for organic muscle/clay blending.
    #[default]
    SmoothUnion = 0,
    /// Polynomial smooth subtraction (`smax(a, -b)`) for carving caves, sockets & hollows.
    SmoothSubtract = 1,
    /// Crisp hard union (`min`).
    Union = 2,
    /// Crisp hard subtraction (`max(a, -b)`).
    Subtract = 3,
}

/// Material surface response class inside the SDF raymarcher.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum SdfMatClass {
    /// Standard organic / reptilian scales with Voronoi bump & stripes.
    #[default]
    ReptileHide = 0,
    /// Glossy wet eye / enamel fang / polished obsidian.
    WetGloss = 1,
    /// Chiseled basalt / carved sandstone rock.
    Stone = 2,
    /// Translucent glowing molten amber crystal.
    AmberCrystal = 3,
    /// Lush prehistoric foliage / fronds.
    Foliage = 4,
    /// Sculpted earthy sandstone / clay terrain material.
    SculptClay = 5,
}

/// Diagnostic visualization mode for the SDF raymarcher.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum SdfDebugMode3d {
    #[default]
    Pbr = 0,
    /// Visualizes per-pixel raymarch iteration count (deep blue = fast -> gold/crimson = grazing edges).
    StepHeatmap = 1,
    /// Visualizes live distance-field isosurface contour rings across terrain, props & carved caves!
    IsoContours = 2,
}

/// One analytic SDF primitive (used for articulated skeletal limbs, props, or sculpt stamps).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SdfPrim3d {
    /// Primary point / center in world space (or capsule start `a`).
    pub a: WorldPos3,
    /// Secondary point in world space (capsule end `b`, or box half-extents / ellipsoid radii encoded as offset from `a`).
    pub b: WorldPos3,
    /// Primary radius (capsule start radius, sphere radius, box bevel, or torus major radius).
    pub r0: Fx,
    /// Secondary radius (tapered capsule end radius, torus minor radius, or 0 to match `r0`).
    pub r1: Fx,
    /// Polynomial smooth blend factor `k` (in meters, e.g. `0.12`).
    pub smooth_k: Fx,
    pub kind: SdfPrimKind,
    pub op: SdfBoolOp,
    pub mat_class: SdfMatClass,
    pub color: Color,
    pub roughness: u8,
    pub emissive: Rgba,
    pub emissive_strength: Fx,
}

/// Tight bounding-volume group accelerating articulated SDF characters & complex props.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SdfGroup3d {
    pub bound_center: WorldPos3,
    pub bound_radius: Fx,
    pub first_prim: u16,
    pub prim_count: u16,
    /// Optional tint multiplier (e.g. hit-flash or lit/dormant shrine state).
    pub tint: Color,
    /// Group role: `0` = articulated character (scales/eye detail), `1` = shrine/prop.
    pub role: u8,
}

/// One real-time interactive environment sculpt / carve / deform CSG operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SdfSculptEdit3d {
    pub a: WorldPos3,
    pub b: WorldPos3,
    pub radius: Fx,
    pub smooth_k: Fx,
    pub kind: SdfPrimKind,
    pub op: SdfBoolOp,
    pub mat_class: SdfMatClass,
    pub color: Color,
    pub roughness: u8,
    pub emissive: Rgba,
    pub emissive_strength: Fx,
}

/// Live translucent 3D sculpt brush cursor rendered directly at the raymarched SDF surface hit!
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SdfBrushPreview3d {
    pub pos: WorldPos3,
    pub radius: Fx,
    pub color: Color,
    /// `0` = Raise/Add, `1` = Carve/Subtract, `2` = Crystal, `3` = Arch/Bridge
    pub mode: u8,
}

/// Complete real-time raymarched SDF scene attached to `DrawList3d`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SdfScene3d {
    pub enabled: bool,
    pub debug_mode: SdfDebugMode3d,
    /// Animation clock in seconds (fixed-point) for gentle creek ripples & crystal shimmer.
    pub time_sec: Fx,
    /// World-space bounding-volume groups (characters, shrines, arches).
    pub groups: Vec<SdfGroup3d>,
    /// Flat array of analytic SDF primitives referenced by `groups`.
    pub prims: Vec<SdfPrim3d>,
    /// Real-time persistent user sculpt / carve / deform CSG edits applied onto the environment SDF.
    pub sculpt_edits: Vec<SdfSculptEdit3d>,
    /// Optional glowing 3D brush preview cursor on the live SDF surface.
    pub brush_preview: Option<SdfBrushPreview3d>,
    /// Optional world-space focus center (e.g. hero position) for extra terrain micro-detail precision.
    pub focus_pos: WorldPos3,
    /// Flag mask: bit 0 = enable analytical prehistoric canyon & creek environment.
    pub env_flags: u32,
    /// Up to 4 shrine awakening states (0=dormant, 1=lit, >1=pulsing).
    pub shrine_states: [u8; 4],
    /// Extra custom vector (e.g. hero forward direction for directional effects).
    pub extra: Vec3Fx,
}
