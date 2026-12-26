//! What a game asks of the renderer beyond its draw list: cameras with viewports, render targets, post passes,
//! material parameters and a fixed low resolution. Plain data with no GPU types; `Game::render` writes a
//! `RenderPlan` for each tick and the renderer reads it. Nothing here feeds back into the simulation.

use crate::draw::{DrawList, Rgba, SpriteId, View};
use crate::prelude::*;
use core::ops::RangeInclusive;
use fixed::Fx;

/// One of up to four cameras. Cameras draw in ascending id, later over earlier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CameraId(pub u8);

/// A render target. Targets render in ascending id, and inside a target only lower ids can be drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TargetId(pub u16);

/// A material shader, named as in its [`ShaderSource`]. Two ids are equal when their names are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MaterialId(&'static str);

impl MaterialId {
    pub const fn new(name: &'static str) -> MaterialId {
        MaterialId(name)
    }

    pub const fn name(self) -> &'static str {
        self.0
    }
}

/// Which function a shader file provides: `material` for sprite-like items or `post` for a full-screen pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShaderKind {
    Material,
    Post,
}

/// A game's WGSL, usually embedded with `include_str!`. `name` is the file stem, `shaders/<name>.wgsl`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShaderSource {
    pub name: &'static str,
    pub kind: ShaderKind,
    pub wgsl: &'static str,
}

impl ShaderSource {
    pub const fn material(name: &'static str, wgsl: &'static str) -> ShaderSource {
        ShaderSource {
            name,
            kind: ShaderKind::Material,
            wgsl,
        }
    }

    pub const fn post(name: &'static str, wgsl: &'static str) -> ShaderSource {
        ShaderSource {
            name,
            kind: ShaderKind::Post,
            wgsl,
        }
    }
}

const HALF: Fx = Fx(1 << 15);

/// Fractions of the scene, origin top left, y down. Each field is an `Fx` in 0..=1 (raw 0..=65536).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Viewport {
    pub x: Fx,
    pub y: Fx,
    pub w: Fx,
    pub h: Fx,
}

impl Viewport {
    pub const FULL: Viewport = Viewport::new(Fx::ZERO, Fx::ZERO, Fx::ONE, Fx::ONE);
    pub const LEFT_HALF: Viewport = Viewport::new(Fx::ZERO, Fx::ZERO, HALF, Fx::ONE);
    pub const RIGHT_HALF: Viewport = Viewport::new(HALF, Fx::ZERO, HALF, Fx::ONE);
    pub const TOP_HALF: Viewport = Viewport::new(Fx::ZERO, Fx::ZERO, Fx::ONE, HALF);
    pub const BOTTOM_HALF: Viewport = Viewport::new(Fx::ZERO, HALF, Fx::ONE, HALF);

    pub const fn new(x: Fx, y: Fx, w: Fx, h: Fx) -> Viewport {
        Viewport { x, y, w, h }
    }

    /// 0 top left, 1 top right, 2 bottom left, 3 bottom right (counted modulo 4).
    pub const fn quadrant(index: u8) -> Viewport {
        let x = if index % 2 == 1 { HALF } else { Fx::ZERO };
        let y = if index % 4 >= 2 { HALF } else { Fx::ZERO };
        Viewport::new(x, y, HALF, HALF)
    }

    /// `[x, y, w, h]` in whole pixels of an area of `size`, or `None` when that is empty. Each edge is
    /// `floor(clamp(f, 0, 1) * n)`, so neighbouring viewports share edges with no gap or overlap.
    pub fn pixels(self, size: [u32; 2]) -> Option<[u32; 4]> {
        let edge = |f: i64, n: u32| (f.clamp(0, 65536) as u64 * u64::from(n) / 65536) as u32;
        let span = |start: Fx, len: Fx, n: u32| {
            let a = edge(i64::from(start.0), n);
            let b = edge((i64::from(start.0) + i64::from(len.0)).min(65536), n);
            (a, b.saturating_sub(a))
        };
        let (x, w) = span(self.x, self.w, size[0]);
        let (y, h) = span(self.y, self.h, size[1]);
        (w > 0 && h > 0).then_some([x, y, w, h])
    }
}

/// An inclusive range of sprite layers. Shapes are layer 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayerRange {
    pub min: i8,
    pub max: i8,
}

impl LayerRange {
    pub const ALL: LayerRange = LayerRange {
        min: i8::MIN,
        max: i8::MAX,
    };

    pub const fn contains(self, layer: i8) -> bool {
        self.min <= layer && layer <= self.max
    }
}

impl From<RangeInclusive<i8>> for LayerRange {
    fn from(r: RangeInclusive<i8>) -> LayerRange {
        LayerRange {
            min: *r.start(),
            max: *r.end(),
        }
    }
}

/// One camera: a view of the world drawn into a rectangle of the scene.
#[derive(Clone, Debug, PartialEq)]
pub struct CameraDesc {
    pub view: View,
    pub viewport: Viewport,
    /// The world items drawn, by layer.
    pub layers: LayerRange,
    /// `None` uses `Game::ambient`.
    pub ambient: Option<u8>,
    /// `None` does not clear, so the scene's background shows.
    pub clear: Option<Rgba>,
    /// World-stage passes inside the viewport.
    pub post: Vec<PostPass>,
    /// Maps the mouse. With no camera marked, the lowest id does.
    pub pointer: bool,
    /// Places the audio listener. With no camera marked, the lowest id does.
    pub listener: bool,
}

impl CameraDesc {
    pub fn new(view: View) -> CameraDesc {
        CameraDesc {
            view,
            viewport: Viewport::FULL,
            layers: LayerRange::ALL,
            ambient: None,
            clear: None,
            post: Vec::new(),
            pointer: false,
            listener: false,
        }
    }
    pub fn viewport(self, viewport: Viewport) -> Self {
        CameraDesc { viewport, ..self }
    }
    pub fn layers(self, r: impl Into<LayerRange>) -> Self {
        CameraDesc {
            layers: r.into(),
            ..self
        }
    }
    pub fn ambient(self, a: u8) -> Self {
        CameraDesc {
            ambient: Some(a),
            ..self
        }
    }
    pub fn clear(self, c: Rgba) -> Self {
        CameraDesc {
            clear: Some(c),
            ..self
        }
    }
    pub fn post(mut self, p: PostPass) -> Self {
        self.post.push(p);
        self
    }
    pub fn pointer(self) -> Self {
        CameraDesc {
            pointer: true,
            ..self
        }
    }
    pub fn listener(self) -> Self {
        CameraDesc {
            listener: true,
            ..self
        }
    }
}

/// What a target draws: the game's world items in a layer range, or its own draw list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetContent {
    Layers(LayerRange),
    List,
}

/// How a drawn target is sampled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    Nearest,
    Linear,
}

/// An offscreen texture of `size` pixels, rendered through `view` every frame and drawn with `DrawItem::Target`.
#[derive(Clone, Debug, PartialEq)]
pub struct TargetDesc {
    pub size: [u16; 2],
    pub view: View,
    pub content: TargetContent,
    pub ambient: Option<u8>,
    pub clear: Rgba,
    pub filter: Filter,
    pub post: Vec<PostPass>,
}

impl TargetDesc {
    pub fn new(size: [u16; 2], view: View) -> TargetDesc {
        TargetDesc {
            size,
            view,
            content: TargetContent::Layers(LayerRange::ALL),
            ambient: None,
            clear: Rgba::new(0, 0, 0, 0),
            filter: Filter::Nearest,
            post: Vec::new(),
        }
    }
    pub fn layers(self, r: impl Into<LayerRange>) -> Self {
        TargetDesc {
            content: TargetContent::Layers(r.into()),
            ..self
        }
    }
    pub fn list(self) -> Self {
        TargetDesc {
            content: TargetContent::List,
            ..self
        }
    }
    pub fn ambient(self, a: u8) -> Self {
        TargetDesc {
            ambient: Some(a),
            ..self
        }
    }
    pub fn clear(self, clear: Rgba) -> Self {
        TargetDesc { clear, ..self }
    }
    pub fn filter(self, filter: Filter) -> Self {
        TargetDesc { filter, ..self }
    }
    pub fn post(mut self, p: PostPass) -> Self {
        self.post.push(p);
        self
    }
}

/// How the fixed low resolution scene fills the output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
    /// By the largest whole number that fits.
    Integer,
    /// By the largest factor that fits.
    Fit,
}

/// Where screen items draw in the fixed low resolution mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HudResolution {
    /// After the upscale, at the output's resolution.
    Native,
    /// Into the low resolution scene, before the upscale.
    Fixed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Resolution {
    #[default]
    Native,
    Fixed {
        size: [u16; 2],
        scale: Scale,
        hud: HudResolution,
    },
}

/// `World` runs over the scene after lighting and before screen items; `Final` runs over everything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PostStage {
    World,
    Final,
}

/// An extra texture for a material or a pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureRef {
    Target(TargetId),
    Sprite { sprite: SpriteId, frame: u16 },
}

/// A full-screen pass. Sizes are in virtual pixels (1/720 of the output height).
#[derive(Clone, Debug, PartialEq)]
pub enum PostPass {
    Bloom {
        threshold: u8,
        intensity: Fx,
        radius: u8,
    },
    Crt {
        curvature: Fx,
        scanlines: u8,
        mask: u8,
    },
    Grade {
        exposure: Fx,
        contrast: Fx,
        saturation: Fx,
        tint: Rgba,
    },
    Lut {
        lut: SpriteId,
        frame: u16,
        strength: u8,
    },
    Vignette {
        strength: u8,
        radius: Fx,
        color: Rgba,
    },
    Pixelate {
        cell: u8,
    },
    Chromatic {
        offset: Fx,
    },
    /// A colour vision filter; `strength` (0 to 255, `n / 255`) blends from the input to the filtered colour.
    ColorFilter {
        filter: ColorFilter,
        strength: u8,
    },
    Custom {
        shader: &'static str,
        params: [[Fx; 4]; 4],
        textures: [Option<TextureRef>; 2],
    },
    /// A scene transition's cover (QW-5): `coverage` (0 to 1) of the whole output, letterbox bars included, in
    /// `color` (its alpha scales the cover). Push it last in the Final stage, so it covers the UI too and no later
    /// pass bends it; when the Final chain is over its limit the plan keeps it and drops an earlier pass.
    /// `center` is the iris's centre in virtual screen pixels. `game::transition::ScreenTransition` makes one.
    Transition {
        shape: TransitionShape,
        coverage: Fx,
        center: [i16; 2],
        color: Rgba,
    },
}

/// How a scene transition covers the screen.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum TransitionShape {
    /// The whole screen blends to the colour.
    Fade,
    /// The colour sweeps in from one edge.
    Wipe(WipeFrom),
    /// A circle around the centre closes in.
    Iris,
}

/// The edge a wipe starts from.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum WipeFrom {
    Left,
    Right,
    Top,
    Bottom,
}

/// A colour vision filter for the Final stage (Q-4): correction for players with a colour vision deficiency, the
/// same deficiencies simulated so a designer can check a game, or higher contrast. Presentation only. It is plain
/// data a game can keep in its config: in JSON `"off"`, `"protanopia"`, `"simulate_tritanopia"` and so on.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ColorFilter {
    /// No filter.
    #[default]
    Off,
    /// Correction for red-blind players: red and green differences moved to where they can be seen.
    Protanopia,
    /// Correction for green-blind players.
    Deuteranopia,
    /// Correction for blue-blind players: blue and yellow differences moved into red and green.
    Tritanopia,
    /// Shows the picture as a red-blind player sees it.
    SimulateProtanopia,
    /// Shows the picture as a green-blind player sees it.
    SimulateDeuteranopia,
    /// Shows the picture as a blue-blind player sees it.
    SimulateTritanopia,
    /// Stronger contrast and saturation.
    HighContrast,
}

impl ColorFilter {
    /// Every filter, `Off` first, in a fixed order (for an options list).
    pub const ALL: [ColorFilter; 8] = [
        ColorFilter::Off,
        ColorFilter::Protanopia,
        ColorFilter::Deuteranopia,
        ColorFilter::Tritanopia,
        ColorFilter::SimulateProtanopia,
        ColorFilter::SimulateDeuteranopia,
        ColorFilter::SimulateTritanopia,
        ColorFilter::HighContrast,
    ];
}

/// The quality tier. `Reduced` changes only bloom and the target size cap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    Full,
    Reduced,
}

/// How much of the 3D picture is drawn: its pixels, its shadow map and its glow. 2D and text always draw at the
/// screen's own pixels. Best first, so the lower of two is their `max`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Detail {
    #[default]
    Full,
    High,
    Medium,
    Low,
}

impl Detail {
    pub const ALL: [Detail; 4] = [Detail::Full, Detail::High, Detail::Medium, Detail::Low];

    /// `full`, `high`, `medium` or `low`.
    pub fn name(self) -> &'static str {
        ["full", "high", "medium", "low"][self as usize]
    }

    /// The level with this [`name`](Detail::name).
    pub fn named(name: &str) -> Option<Detail> {
        Detail::ALL.into_iter().find(|d| d.name() == name)
    }
}

/// How the renderer reads an ambient level (`Game::ambient`, `CameraDesc::ambient`, `TargetDesc::ambient`).
/// `Linear`, the default, multiplies the world's linear light by `level / 255`, so ambient 64 shows a white floor at
/// sRGB 137, more than half as bright as daylight; every game made before `Perceptual` existed looks this way.
/// `Perceptual` reads the level as sRGB, so a white floor shows at the level itself (64 shows as 64) and each step
/// looks like the same change in brightness. Lights add over the ambient either way, unchanged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AmbientScale {
    #[default]
    Linear,
    Perceptual,
}

/// The sixteen parameters and two extra textures of a material for one frame.
pub type MaterialParams = ([[Fx; 4]; 4], [Option<TextureRef>; 2]);

/// Everything a game asks of the renderer for one tick besides its draw list. The runner clears it and calls
/// `Game::render` after `Game::draw` every tick. A default plan draws exactly as a game without one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RenderPlan {
    cameras: Vec<(CameraId, CameraDesc)>,
    targets: Vec<(TargetId, TargetDesc, DrawList)>,
    world: Vec<PostPass>,
    last: Vec<PostPass>,
    params: Vec<(MaterialId, MaterialParams)>,
    resolution: Resolution,
    quality: Option<Quality>,
    ambient_scale: AmbientScale,
    /// `light_height`, when set; `None` is the default, one half.
    light_height: Option<Fx>,
}

/// The light height a plan has unless it sets one (`RenderPlan::light_height`): half of each light's radius.
pub const DEFAULT_LIGHT_HEIGHT: Fx = Fx::ratio(1, 2);

impl RenderPlan {
    /// Declares camera `id`; a repeated id replaces the earlier camera in place.
    pub fn camera(&mut self, id: CameraId, desc: CameraDesc) {
        match self.cameras.iter_mut().find(|c| c.0 == id) {
            Some(c) => c.1 = desc,
            None => self.cameras.push((id, desc)),
        }
    }

    /// Declares target `id` and returns its own draw list (used when its content is `List`). A repeated id
    /// replaces the earlier target in place, with an empty list.
    pub fn target(&mut self, id: TargetId, desc: TargetDesc) -> &mut DrawList {
        let i = match self.targets.iter().position(|t| t.0 == id) {
            Some(i) => {
                self.targets[i] = (id, desc, DrawList::default());
                i
            }
            None => {
                self.targets.push((id, desc, DrawList::default()));
                self.targets.len() - 1
            }
        };
        &mut self.targets[i].2
    }

    /// Adds a pass to the end of a main stage.
    pub fn post(&mut self, stage: PostStage, pass: PostPass) {
        match stage {
            PostStage::World => self.world.push(pass),
            PostStage::Final => self.last.push(pass),
        }
    }

    /// Adds a colour vision filter at full strength to the end of the Final stage, so it runs over everything drawn,
    /// screen items too; `Off` adds nothing. A game keeps the player's choice in its config or state and calls this
    /// from `Game::render`, after any `post` of its own, so the filter sees the finished picture. Presentation only:
    /// it never changes a hash or a replay.
    pub fn color_filter(&mut self, filter: ColorFilter) {
        if filter != ColorFilter::Off {
            let pass = PostPass::ColorFilter {
                filter,
                strength: 255,
            };
            self.last.push(pass);
        }
    }

    /// Sets the parameters of `material` for this frame, replacing any set before.
    pub fn material_params(
        &mut self,
        material: MaterialId,
        params: [[Fx; 4]; 4],
        textures: [Option<TextureRef>; 2],
    ) {
        match self.params.iter_mut().find(|p| p.0 == material) {
            Some(p) => p.1 = (params, textures),
            None => self.params.push((material, (params, textures))),
        }
    }

    pub fn resolution(&mut self, resolution: Resolution) {
        self.resolution = resolution;
    }

    pub fn quality(&mut self, quality: Quality) {
        self.quality = Some(quality);
    }

    /// Sets how every ambient level this frame is read (see `AmbientScale`). Presentation only, like the rest of the
    /// plan. A plan that sets nothing else still draws on the plain path.
    pub fn ambient_scale(&mut self, scale: AmbientScale) {
        self.ambient_scale = scale;
    }

    /// Sets how high every light stands above the sprites it shades, as a fraction of its radius, for normal-mapped
    /// sprites (a higher light shades their relief more evenly, a lower one rakes across it). Clamped to
    /// `1/16 ..= 4`; one half by default. One value for the frame; it changes nothing where no drawn sprite has a
    /// normal map. Presentation only, like the rest of the plan; a plan that sets nothing else still draws on the
    /// plain path.
    pub fn light_height(&mut self, height: Fx) {
        self.light_height = Some(height.clamp(Fx::ratio(1, 16), Fx::from_int(4)));
    }

    /// The light height this plan draws with (`light_height`), `DEFAULT_LIGHT_HEIGHT` unless set.
    pub fn light_height_fraction(&self) -> Fx {
        self.light_height.unwrap_or(DEFAULT_LIGHT_HEIGHT)
    }

    /// Back to the default plan.
    pub fn clear(&mut self) {
        *self = RenderPlan::default();
    }

    /// Whether the plan asks for nothing, so the renderer can draw exactly as it does without one.
    pub fn is_default(&self) -> bool {
        *self == RenderPlan::default()
    }

    /// Whether the plan asks for nothing beyond its ambient scale and light height, which the plain path draws too.
    pub fn is_plain(&self) -> bool {
        let only_lighting = RenderPlan {
            ambient_scale: self.ambient_scale,
            light_height: self.light_height,
            ..RenderPlan::default()
        };
        *self == only_lighting
    }

    pub fn ambient_scale_mode(&self) -> AmbientScale {
        self.ambient_scale
    }

    pub fn cameras(&self) -> &[(CameraId, CameraDesc)] {
        &self.cameras
    }

    pub fn targets(&self) -> &[(TargetId, TargetDesc, DrawList)] {
        &self.targets
    }

    pub fn passes(&self, stage: PostStage) -> &[PostPass] {
        match stage {
            PostStage::World => &self.world,
            PostStage::Final => &self.last,
        }
    }

    pub fn params(&self, material: MaterialId) -> Option<&MaterialParams> {
        self.params.iter().find(|p| p.0 == material).map(|p| &p.1)
    }

    pub fn resolution_mode(&self) -> Resolution {
        self.resolution
    }

    pub fn quality_override(&self) -> Option<Quality> {
        self.quality
    }
}

/// A material on one drawn item, with four numbers of its own (`custom` in the shader).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MaterialUse {
    pub material: MaterialId,
    pub params: [Fx; 4],
}

impl MaterialUse {
    pub const fn new(material: MaterialId, params: [Fx; 4]) -> MaterialUse {
        MaterialUse { material, params }
    }
}
