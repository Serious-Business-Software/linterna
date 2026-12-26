//! A frame to draw: shape and atlas sprite instances in batches that share a pipeline and a camera, ordered by space
//! (world, then screen), then layer, then list order, plus the world lights and the ambient level they add to.

use crate::draw_list::{
    decimal_digits, fx_units, interpolated_mesh_points, place, place_angle, push_shape, q4, visible,
};
use crate::instance::SpriteInstance;
use crate::mesh::MeshVertex;
use crate::normal_table::{NormalTable, normal_table};
use crate::plan::takes_material;
use crate::plan::uniforms::fx_to_f32;
use crate::present::Camera;
use crate::sprites::{SpriteKind, digit_cell};
use crate::video::{VideoFrames, VideoKey};
use bytemuck::{Pod, Zeroable};
use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::render::{AmbientScale, MaterialId, MaterialUse, TargetId};
use game::text::{Align, FontId};
use game::{
    Atlas, BlendMode, ClipRect, Color, DrawItem, DrawList, OccluderShape, Rgba, SCREEN_SIZE, Space,
    TextEffect,
};
use std::ops::Range;

/// One atlas sprite for the GPU.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug, PartialEq)]
pub struct AtlasInstance {
    /// Centre relative to the camera, in units.
    pub pos: [f32; 2],
    /// Half size in units.
    pub half: [f32; 2],
    /// The frame's rectangle on its page in pixels: `x | y << 16`, then `w | h << 16`.
    pub rect: [u32; 2],
    /// `page | tint << 8 | flip_x << 16`, plus `GLYPH_PAGE_BIT` for a glyph, which samples a glyph page instead: there
    /// `page` is the glyph's font slot in the chain, and slot `n` is layer `layers - 1 - n`.
    pub packed: u32,
}

/// One world light for the GPU's light buffer.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug, PartialEq)]
pub struct LightInstance {
    /// Centre relative to the camera, in units.
    pub pos: [f32; 2],
    /// Reach in units.
    pub radius: f32,
    /// `color | intensity << 8`, plus `SHADOW_LIGHT_BIT` when the light casts shadows.
    pub packed: u32,
}

/// Set in `LightInstance::packed` when a light opts into 2D cast shadows (`DrawItem::LightEx { shadows: true }`).
pub const SHADOW_LIGHT_BIT: u32 = 1 << 16;

/// A sprite is never drawn smaller than this many pixels per side, so distant enemies do not vanish.
pub const MIN_QUAD_PIXELS: f32 = 2.0;

/// Maximum occluder edges kept per frame; extra edges past this cap are ignored.
pub const MAX_OCCLUDER_EDGES: usize = 2048;

/// Maximum shadow-casting lights per frame; extra shadow lights render without shadows instead of failing.
pub const MAX_SHADOW_LIGHTS: usize = 16;

/// One world-space occluder edge relative to the camera, in units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OccluderEdge {
    pub a: [f32; 2],
    pub b: [f32; 2],
}

impl AtlasInstance {
    /// A rotated sprite instance. It shares the 28 byte layout with `AtlasInstance`, but the packed
    /// word carries `page | tint << 8 | flip_x << 12 | flip_y << 13` and the top 16 bits of the
    /// `u32` angle in bits 16..32. The transformed atlas pipeline reads it this way.
    pub fn transformed(
        pos: [f32; 2],
        half: [f32; 2],
        rect: [u32; 2],
        page: u16,
        tint: u8,
        angle: Angle,
        flips: [bool; 2],
    ) -> AtlasInstance {
        AtlasInstance {
            pos,
            half,
            rect,
            packed: u32::from(page)
                | u32::from(tint) << 8
                | u32::from(flips[0]) << 12
                | u32::from(flips[1]) << 13
                | (angle.bits() & 0xffff_0000),
        }
    }

    /// The angle quantized to its top 16 bits: one unit of the packed field is 1/65536 of a turn.
    pub const fn transformed_angle(&self) -> Angle {
        Angle(self.packed & 0xffff_0000)
    }

    pub const fn transformed_page(&self) -> u16 {
        (self.packed & 0xff) as u16
    }

    pub const fn transformed_tint(&self) -> u8 {
        ((self.packed >> 8) & 0xf) as u8
    }

    pub const fn transformed_flip_x(&self) -> bool {
        (self.packed >> 12) & 1 == 1
    }

    pub const fn transformed_flip_y(&self) -> bool {
        (self.packed >> 13) & 1 == 1
    }
}

/// Set in `AtlasInstance::packed` for a text glyph.
pub const GLYPH_PAGE_BIT: u32 = 1 << 17;
/// Set in `AtlasInstance::packed` for a `DrawItem::Fill`, which samples nothing: `rect` is then the colour
/// (`Rgba::packed`) and the shape (0 a rectangle, 1 an ellipse).
pub const FILL_BIT: u32 = 1 << 18;
/// Set in `AtlasInstance::packed` for a snapped screen item: the screen pass rounds its corners to whole output
/// pixels and breaks texel ties one way (`atlas.wgsl`), so it rasterises the same on every conforming GPU.
pub const SNAP_BIT: u32 = 1 << 19;

/// One video quad (`DrawItem::Video`) drawn by a `Pipe::Video(VideoKey)` batch, sampling the texture bound to
/// the batch's slot; the fields match a `TargetInstance`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug, PartialEq)]
pub struct VideoInstance {
    /// Centre relative to the camera, and half size, in units.
    pub pos: [f32; 2],
    pub half: [f32; 2],
    /// The source rectangle `[x0, y0, x1, y1]` in clip pixels; the shader clamps it to the frame.
    pub source: [f32; 4],
    /// The top 16 bits of the angle, then `flip_x | flip_y << 1` in the low bits.
    pub packed: u32,
    /// The tint, `Rgba::packed`.
    pub tint: u32,
}

/// Which pipeline draws a batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pipe {
    /// The generated, alpha-tested shapes (`SpriteInstance`).
    Shapes,
    /// The game's atlas sprites, alpha blended (`AtlasInstance`).
    Atlas,
    /// Rotated shapes (`SpriteInstance` with the transformed packing).
    TransformedShapes,
    /// Rotated atlas sprites (`AtlasInstance` with the transformed packing).
    TransformedAtlas,
    /// Render target `TargetId` drawn as sprites (`TargetInstance`).
    Target(TargetId),
    /// `DrawItem::Video` quads for one distinct key (`VideoInstance`, a quad per item), sampling the 2D video
    /// texture bound to its slot.
    Video(crate::video::VideoKey),
    /// Polygons and strokes as coloured triangles (`MeshVertex`, three per triangle); a batch's
    /// range indexes `Frame::meshes`.
    Mesh,
    /// Textured meshes as triangles sampling the atlas (`TexturedVertex`, three per triangle); a batch's range
    /// indexes `Frame::textured`.
    TexturedMesh,
    /// Items drawn with `material` compiled for `family`: `source` is the atlas page of the atlas families, the
    /// target id of `Target` and 0 for `Fill`. The instances are the family's own (`sprites`, or `targets` for
    /// `Target`), with their parameters index for index in `sprite_params` or `target_params`.
    Material {
        family: Family,
        source: u16,
        material: MaterialId,
    },
}

/// The item families a material is compiled for (render contract, WGSL ABI), each with its own vertex stage and
/// its own meaning of `ln_sprite`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Family {
    /// `Sprite` and `SpriteRect`.
    Atlas,
    /// `SpriteEx`.
    TransformedAtlas,
    Target,
    Fill,
}

impl Family {
    pub const ALL: [Family; 4] = [
        Family::Atlas,
        Family::TransformedAtlas,
        Family::Target,
        Family::Fill,
    ];

    /// The pipe that draws the family's items without a material.
    pub fn plain(self, source: u16) -> Pipe {
        match self {
            Family::Atlas | Family::Fill => Pipe::Atlas,
            Family::TransformedAtlas => Pipe::TransformedAtlas,
            Family::Target => Pipe::Target(TargetId(source)),
        }
    }
}

/// One render target drawn like a sprite, for the GPU.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug, PartialEq)]
pub struct TargetInstance {
    /// Centre relative to the camera, and half size, in units.
    pub pos: [f32; 2],
    pub half: [f32; 2],
    /// The source rectangle `[x0, y0, x1, y1]` in target pixels; the shader clamps it to the target.
    pub source: [f32; 4],
    /// The top 16 bits of the angle, then `flip_x | flip_y << 1` in the low bits.
    pub packed: u32,
    /// The tint, `Rgba::packed`.
    pub tint: u32,
}

/// A run of instances drawn with one pipeline and one camera: `range` indexes `Frame::shapes` or `Frame::sprites`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Batch {
    pub space: Space,
    pub pipe: Pipe,
    pub range: Range<u32>,
}

pub struct Frame {
    pub shapes: Vec<SpriteInstance>,
    pub sprites: Vec<AtlasInstance>,
    pub targets: Vec<TargetInstance>,
    /// The video quads (`Pipe::Video`), one per drawn `DrawItem::Video` whose provider had the frame.
    pub videos: Vec<VideoInstance>,
    /// The triangle corners of polygon and stroke items (`Pipe::Mesh`).
    pub meshes: Vec<crate::mesh::MeshVertex>,
    /// The triangle corners of textured mesh items (`Pipe::TexturedMesh`).
    pub textured: Vec<crate::mesh_textured::TexturedVertex>,
    /// Each sprite's material parameters (`MaterialUse::params`), index for index with `sprites`; zero for plain
    /// items, and shorter than `sprites` when the last sprites are plain.
    pub sprite_params: Vec<[f32; 4]>,
    /// The same for `targets`.
    pub target_params: Vec<[f32; 4]>,
    pub batches: Vec<Batch>,
    /// The atlas of the first sprite in the list. Sprites from any other atlas are skipped.
    pub atlas: Option<&'static Atlas>,
    /// The font chain of the first text item. Text in any other font or chain is skipped.
    pub font: Option<FontId>,
    /// Text that could not draw at all, by font and size, each once: 0 px, or a font packed at no size (any other
    /// size draws from the font's nearest packed size, scaled). The composer reports each once.
    pub undrawn_text: Vec<(FontId, u16)>,
    /// The world lights, drawn into the light buffer that multiplies the world batches when `ambient` is below 255.
    pub lights: Vec<LightInstance>,
    /// Custom light colours (CL contract decision 3), index for index with `lights`: `Rgba::packed` for a light in
    /// `Color::Rgba`, 0 for "the palette index in `packed`". It may be shorter than `lights`; missing words are 0.
    pub light_colors: Vec<u32>,
    /// Custom tints (CL contract decision 3), index for index with `sprites`: `Rgba::packed` for an atlas sprite or
    /// glyph in `Color::Rgba`, 0 for "the palette index in `packed`" (fills carry their colour in `rect`). It may be
    /// shorter than `sprites`; missing words are 0.
    pub sprite_colors: Vec<u32>,
    /// Sprite flashes (`DrawList::push_flashed`), index for index with `sprites`: `Rgba::packed` for a flashed atlas
    /// sprite, whose colour moves toward the flash's colour by its alpha after the tint, 0 for no flash. It may be
    /// shorter than `sprites`; missing words are 0, so a frame without flashes leaves it empty.
    pub sprite_flashes: Vec<u32>,
    /// Where each atlas instance's normal map is (CL contract decision 4), index for index with `sprites`:
    /// `x | y << 16`, `w | h << 16`, page, and 1 when mapped. Only world sprites whose image has a normal map have
    /// an entry, so it is empty in a frame without one and may be shorter than `sprites`; missing entries are 0.
    pub sprite_normals: Vec<[u32; 4]>,
    /// How high lights stand above what they shade, as a fraction of each light's radius
    /// (`RenderPlan::light_height`), reset to one half by `clear`.
    pub light_height: f32,
    /// The world occluder edges, relative to the camera in units, capped at `MAX_OCCLUDER_EDGES`.
    pub occluders: Vec<OccluderEdge>,
    /// Set when the frame drew more than `MAX_OCCLUDER_EDGES` edges. The frame's lights then render without
    /// shadows: a partial set of edges would leak light through the walls it dropped.
    pub occluders_overflowed: bool,
    /// The game's ambient level (see `game::Game::ambient`), reset to 255 by `clear`.
    pub ambient: u8,
    /// How `ambient` is read (`RenderPlan::ambient_scale`), reset to `Linear` by `clear`.
    pub ambient_scale: AmbientScale,
    /// The camera screen items draw through; `None` is the virtual screen (`screen_camera`).
    pub screen: Option<Camera>,
    /// The batches drawn inside a clip (virtual screen pixels), by batch index, in ascending order. Batches split
    /// where the clip changes.
    pub clips: Vec<(usize, ClipRect)>,
    /// The batches drawn with a blend mode other than `Alpha`, by batch index, in ascending order. Batches split
    /// where the mode changes.
    pub blends: Vec<(usize, BlendMode)>,
    order: Vec<(Space, i8, usize)>,
    /// The normal maps of `atlas`, looked up once per frame when a world sprite first needs them.
    normals: Option<NormalTable>,
}

impl Default for Frame {
    fn default() -> Frame {
        Frame {
            shapes: Vec::new(),
            sprites: Vec::new(),
            targets: Vec::new(),
            videos: Vec::new(),
            meshes: Vec::new(),
            textured: Vec::new(),
            sprite_params: Vec::new(),
            target_params: Vec::new(),
            batches: Vec::new(),
            atlas: None,
            font: None,
            undrawn_text: Vec::new(),
            lights: Vec::new(),
            light_colors: Vec::new(),
            sprite_colors: Vec::new(),
            sprite_flashes: Vec::new(),
            sprite_normals: Vec::new(),
            light_height: 0.5,
            occluders: Vec::new(),
            occluders_overflowed: false,
            ambient: 255,
            ambient_scale: AmbientScale::Linear,
            screen: None,
            clips: Vec::new(),
            blends: Vec::new(),
            order: Vec::new(),
            normals: None,
        }
    }
}

impl Frame {
    pub fn clear(&mut self) {
        self.shapes.clear();
        self.sprites.clear();
        self.targets.clear();
        self.videos.clear();
        self.meshes.clear();
        self.textured.clear();
        self.sprite_params.clear();
        self.target_params.clear();
        self.batches.clear();
        self.atlas = None;
        self.font = None;
        self.undrawn_text.clear();
        self.lights.clear();
        self.light_colors.clear();
        self.sprite_colors.clear();
        self.sprite_flashes.clear();
        self.sprite_normals.clear();
        self.light_height = 0.5;
        self.occluders.clear();
        self.occluders_overflowed = false;
        self.ambient = 255;
        self.ambient_scale = AmbientScale::Linear;
        self.screen = None;
        self.clips.clear();
        self.blends.clear();
        self.normals = None;
    }

    /// The clip of batch `index`, if it has one.
    pub fn clip(&self, index: usize) -> Option<ClipRect> {
        let i = self.clips.binary_search_by_key(&index, |c| c.0).ok()?;
        Some(self.clips[i].1)
    }

    /// The blend mode of batch `index`: `Alpha` unless the batch has another.
    pub fn blend(&self, index: usize) -> BlendMode {
        let i = self.blends.binary_search_by_key(&index, |b| b.0);
        i.map_or(BlendMode::Alpha, |i| self.blends[i].1)
    }

    /// A frame of already built world shape instances (from `build_draw_list`), in one batch.
    pub fn from_shapes(instances: &[SpriteInstance]) -> Frame {
        let range = 0..instances.len() as u32;
        Frame {
            shapes: instances.to_vec(),
            batches: (!range.is_empty())
                .then_some(Batch {
                    space: Space::World,
                    pipe: Pipe::Shapes,
                    range,
                })
                .into_iter()
                .collect(),
            ..Frame::default()
        }
    }

    fn len(&self, pipe: Pipe) -> u32 {
        match pipe {
            Pipe::Shapes | Pipe::TransformedShapes => self.shapes.len() as u32,
            Pipe::Atlas | Pipe::TransformedAtlas => self.sprites.len() as u32,
            Pipe::Target(_)
            | Pipe::Material {
                family: Family::Target,
                ..
            } => self.targets.len() as u32,
            Pipe::Video(_) => self.videos.len() as u32,
            Pipe::Material { .. } => self.sprites.len() as u32,
            Pipe::Mesh => self.meshes.len() as u32,
            Pipe::TexturedMesh => self.textured.len() as u32,
        }
    }
}

/// The camera for screen items: the whole `SCREEN_SIZE` virtual screen, centred on its middle.
pub fn screen_camera() -> Camera {
    let [w, h] = SCREEN_SIZE;
    Camera {
        center: WorldPos::from_units(Fx::from_int(w / 2), Fx::from_int(h / 2)),
        half_extent_units: [w as f32 / 2.0, h as f32 / 2.0],
    }
}

/// The screen camera and the screen viewport `[x, y, w, h]` for `setup` drawn into an area of `area` pixels (E5
/// rule 5). Without bleed the camera covers the screen's virtual pixels and the viewport is the placed frame; with
/// bleed the viewport is the whole area and the camera maps area pixel `p` to virtual `(p - x) * w / bw` across and
/// `(p - y) * h / bh` down, from the placed frame `[x, y, bw, bh]`. For `Screen::LANDSCAPE` this is `screen_camera()`
/// and `letterbox(area)`.
pub fn screen_camera_in(setup: &game::ScreenSetup, area: [u32; 2]) -> (Camera, [u32; 4]) {
    let [fw, fh] = setup.screen.size.map(f64::from);
    let rect = setup.place(area).rect;
    let frame = Camera {
        center: WorldPos::from_units(
            Fx::ratio(i32::from(setup.screen.size[0]), 2),
            Fx::ratio(i32::from(setup.screen.size[1]), 2),
        ),
        half_extent_units: [(fw / 2.0) as f32, (fh / 2.0) as f32],
    };
    if !setup.screen.bleed || rect[2] == 0 || rect[3] == 0 {
        return (frame, rect);
    }
    let [x, y, bw, bh] = rect.map(f64::from);
    let [w, h] = area.map(f64::from);
    let (sx, sy) = (fw / bw, fh / bh);
    let to_fx = |v: f64| Fx((v * 65536.0).round() as i32);
    let camera = Camera {
        center: WorldPos::from_units(to_fx((w / 2.0 - x) * sx), to_fx((h / 2.0 - y) * sy)),
        half_extent_units: [(w / 2.0 * sx) as f32, (h / 2.0 * sy) as f32],
    };
    (camera, [0, 0, area[0], area[1]])
}

/// `build_frame` with screen items placed through `screen` instead of the virtual screen.
pub fn build_frame_on(
    prev: &DrawList,
    curr: &DrawList,
    t: f32,
    cameras: [&Camera; 2],
    out: &mut Frame,
) {
    build_frame_on_with(prev, curr, t, cameras, None, out);
}

/// [`build_frame_on`] with the host's video pixels: `videos` supplies the frames `DrawItem::Video` items sample,
/// and `None` draws no video items.
pub fn build_frame_on_with(
    prev: &DrawList,
    curr: &DrawList,
    t: f32,
    [camera, screen]: [&Camera; 2],
    videos: Option<&dyn VideoFrames>,
    out: &mut Frame,
) {
    out.clear();
    if *screen != screen_camera() {
        out.screen = Some(*screen);
    }
    let mut order = std::mem::take(&mut out.order);
    order.clear();
    let items = curr.items().iter().enumerate();
    order.extend(items.map(|(i, e)| (curr.space(i), layer(&e.2), i)));
    order.sort_unstable();
    fill(
        prev,
        curr,
        t,
        camera,
        order.iter().map(|o| o.2),
        videos,
        out,
    );
    out.order = order;
}

/// The indices of every item of `list` in the order [`build_frame_on`] draws them: space, layer, then list order.
pub fn draw_order(list: &DrawList) -> Vec<usize> {
    let items = list.items().iter().enumerate();
    let mut order: Vec<_> = items
        .map(|(i, e)| (list.space(i), layer(&e.2), i))
        .collect();
    order.sort_unstable();
    order.into_iter().map(|o| o.2).collect()
}

/// The largest 16:9 rectangle centred in a target of `size` pixels, as whole pixels `[x, y, w, h]`.
pub fn letterbox(size: [u32; 2]) -> [u32; 4] {
    let [w, h] = size.map(u64::from);
    let (bw, bh) = if w * 9 <= h * 16 {
        (w, w * 9 / 16)
    } else {
        (h * 16 / 9, h)
    };
    [(w - bw) / 2, (h - bh) / 2, bw, bh].map(|n| n as u32)
}

pub(crate) fn layer(item: &DrawItem) -> i8 {
    match item {
        DrawItem::Sprite { layer, .. }
        | DrawItem::SpriteRect { layer, .. }
        | DrawItem::SpriteEx { layer, .. }
        | DrawItem::Text { layer, .. }
        | DrawItem::StyledText { layer, .. }
        | DrawItem::Fill { layer, .. }
        | DrawItem::Target { layer, .. }
        | DrawItem::Video { layer, .. }
        | DrawItem::Polygon { layer, .. }
        | DrawItem::Polyline { layer, .. }
        | DrawItem::Mesh { layer, .. } => *layer,
        _ => 0,
    }
}

/// Clears `out` and fills it with the visible items of `curr`, each moved from its match in `prev` by `t` (see
/// `build_draw_list`). World items use `camera`; screen items use `screen_camera`, with y pointing down.
pub fn build_frame(prev: &DrawList, curr: &DrawList, t: f32, camera: &Camera, out: &mut Frame) {
    build_frame_on(prev, curr, t, [camera, &screen_camera()], out);
}

/// [`build_frame`] with the host's video pixels (`None` draws no video items).
pub fn build_frame_with(
    prev: &DrawList,
    curr: &DrawList,
    t: f32,
    camera: &Camera,
    videos: Option<&dyn VideoFrames>,
    out: &mut Frame,
) {
    build_frame_on_with(prev, curr, t, [camera, &screen_camera()], videos, out);
}

/// Clears `out` and fills it with items `indices` of `curr` (in draw order: space, layer, then list order, as
/// `render::plan::items` gives them), each moved from its match in `prev` as `build_frame` moves it. Lights among them
/// are added to the frame's lights.
pub fn build_frame_items(
    prev: &DrawList,
    curr: &DrawList,
    indices: &[usize],
    t: f32,
    camera: &Camera,
    out: &mut Frame,
) {
    out.clear();
    fill(prev, curr, t, camera, indices.iter().copied(), None, out);
}

/// `build_frame_items` with screen items placed through `screen` instead of the virtual screen.
pub fn build_frame_items_on(
    [prev, curr]: [&DrawList; 2],
    indices: &[usize],
    t: f32,
    [camera, screen]: [&Camera; 2],
    out: &mut Frame,
) {
    build_frame_items_on_with([prev, curr], indices, t, [camera, screen], None, out);
}

/// [`build_frame_items_on`] with the host's video pixels (`None` draws no video items).
pub fn build_frame_items_on_with(
    [prev, curr]: [&DrawList; 2],
    indices: &[usize],
    t: f32,
    [camera, screen]: [&Camera; 2],
    videos: Option<&dyn VideoFrames>,
    out: &mut Frame,
) {
    out.clear();
    out.screen = Some(*screen);
    fill(prev, curr, t, camera, indices.iter().copied(), videos, out);
}

#[allow(clippy::too_many_arguments)]
fn fill(
    prev: &DrawList,
    curr: &DrawList,
    t: f32,
    camera: &Camera,
    indices: impl Iterator<Item = usize>,
    videos: Option<&dyn VideoFrames>,
    out: &mut Frame,
) {
    let screen = out.screen.unwrap_or_else(screen_camera);
    for i in indices {
        let space = curr.space(i);
        let cam = if space == Space::Screen {
            &screen
        } else {
            camera
        };
        let mut rel = place(prev, curr, i, t, cam);
        if space == Space::Screen {
            rel[1] = -rel[1];
        }
        let item = &curr.items()[i].2;
        if matches!(item, DrawItem::Light { .. } | DrawItem::LightEx { .. }) {
            if space == Space::World {
                push_light(cam, out, rel, item);
            }
            continue;
        }
        if let DrawItem::Occluder { shape, .. } = item {
            if space == Space::World {
                push_occluder(out, rel, shape);
            }
            continue;
        }
        let lowered = lowered_color(item);
        let pipe = match item {
            DrawItem::RectEx { .. } if lowered.is_some() => Pipe::Mesh,
            _ if lowered.is_some() => Pipe::Atlas,
            DrawItem::SpriteEx { .. } => Pipe::TransformedAtlas,
            DrawItem::RectEx { .. } => Pipe::TransformedShapes,
            DrawItem::Target { target, .. } => Pipe::Target(*target),
            DrawItem::Video { video, frame, .. } => Pipe::Video(VideoKey {
                video: *video,
                frame: *frame,
            }),
            DrawItem::Polygon { .. } | DrawItem::Polyline { .. } => Pipe::Mesh,
            DrawItem::Mesh { .. } => Pipe::TexturedMesh,
            DrawItem::Sprite { .. }
            | DrawItem::SpriteRect { .. }
            | DrawItem::Text { .. }
            | DrawItem::StyledText { .. }
            | DrawItem::Fill { .. } => Pipe::Atlas,
            _ => Pipe::Shapes,
        };
        let start = out.len(pipe);
        match item {
            _ if let Some(color) = lowered => {
                let angle = place_angle(prev, curr, i, t).unwrap_or_default();
                push_lowered_shape(cam, out, rel, item, color, angle)
            }
            DrawItem::Sprite { .. } | DrawItem::SpriteRect { .. } => {
                push_sprite(cam, out, rel, item, space == Space::World)
            }
            DrawItem::SpriteEx { .. } => {
                let angle = place_angle(prev, curr, i, t).unwrap_or_default();
                push_sprite_ex(cam, out, rel, (item, space == Space::World), angle)
            }
            DrawItem::RectEx { .. } => {
                let angle = place_angle(prev, curr, i, t).unwrap_or_default();
                push_rect_ex(cam, out, rel, item, angle)
            }
            DrawItem::Text { .. } | DrawItem::StyledText { .. } => {
                push_text(cam, out, rel, space == Space::Screen, item)
            }
            DrawItem::Fill { .. } => push_fill(cam, out, rel, item),
            DrawItem::Polygon { .. } | DrawItem::Polyline { .. } => {
                crate::mesh::push_mesh(&mut out.meshes, rel, space == Space::Screen, item)
            }
            DrawItem::Mesh { .. } => {
                let flip = space == Space::Screen;
                let moved = interpolated_mesh_points(prev, curr, i, t).unwrap_or_default();
                let (textured, atlas) = (&mut out.textured, &mut out.atlas);
                crate::mesh_textured::push_textured(textured, atlas, rel, flip, item, &moved)
            }
            DrawItem::Target { .. } => {
                let angle = place_angle(prev, curr, i, t).unwrap_or_default();
                push_target(cam, out, rel, item, angle)
            }
            DrawItem::Video { .. } => {
                let angle = place_angle(prev, curr, i, t).unwrap_or_default();
                push_video(cam, out, rel, item, angle, videos)
            }
            _ => push_shape(cam, &mut out.shapes, rel, item),
        }
        let end = out.len(pipe);
        if space == Space::Screen && curr.items()[i].1 && pipe == Pipe::Atlas {
            let range = start as usize..end as usize;
            out.sprites[range]
                .iter_mut()
                .for_each(|s| s.packed |= SNAP_BIT);
        }
        if end == start {
            continue;
        }
        if let Some(flash) = curr.flash(i).filter(|_| is_sprite(item)) {
            out.sprite_flashes.resize(start as usize, 0);
            out.sprite_flashes.resize(end as usize, flash.packed());
        }
        let pipe = match curr.material(i).filter(|_| takes_material(item)) {
            Some(m) => material_pipe(out, pipe, m, start as usize..end as usize),
            None => pipe,
        };
        let clip = curr.clip(i);
        // Material items keep premultiplied alpha.
        let blend = match pipe {
            Pipe::Material { .. } => BlendMode::Alpha,
            _ => curr.blend(i),
        };
        let last = out.batches.len().checked_sub(1);
        let same = last.is_some_and(|b| out.clip(b) == clip && out.blend(b) == blend);
        match out.batches.last_mut() {
            Some(b) if b.space == space && b.pipe == pipe && same => b.range.end = end,
            _ => {
                if let Some(clip) = clip {
                    out.clips.push((out.batches.len(), clip));
                }
                if blend != BlendMode::Alpha {
                    out.blends.push((out.batches.len(), blend));
                }
                out.batches.push(Batch {
                    space,
                    pipe,
                    range: start..end,
                })
            }
        }
    }
}

/// Whether `item` is an atlas sprite, the only kind a flash applies to.
fn is_sprite(item: &DrawItem) -> bool {
    matches!(
        item,
        DrawItem::Sprite { .. } | DrawItem::SpriteRect { .. } | DrawItem::SpriteEx { .. }
    )
}

/// The material pipe of items `range` (the instances one item just pushed), whose plain pipe is `pipe`, with their
/// parameters recorded.
fn material_pipe(out: &mut Frame, pipe: Pipe, m: MaterialUse, range: Range<usize>) -> Pipe {
    let first = out.sprites.get(range.start).map_or(0, |s| s.packed);
    let (family, source) = match pipe {
        Pipe::Target(id) => (Family::Target, id.0),
        Pipe::TransformedAtlas => (Family::TransformedAtlas, (first & 0xff) as u16),
        _ if first & FILL_BIT != 0 => (Family::Fill, 0),
        _ => (Family::Atlas, (first & 0xff) as u16),
    };
    let params = match family {
        Family::Target => &mut out.target_params,
        _ => &mut out.sprite_params,
    };
    params.resize(range.start, [0.0; 4]);
    params.resize(range.end, m.params.map(fx_to_f32));
    let material = m.material;
    Pipe::Material {
        family,
        source,
        material,
    }
}

fn push_light(camera: &Camera, out: &mut Frame, rel: [f32; 2], item: &DrawItem) {
    let (radius, color, intensity, shadows) = match item {
        DrawItem::Light {
            radius,
            color,
            intensity,
            ..
        } => (radius, color, intensity, false),
        DrawItem::LightEx {
            radius,
            color,
            intensity,
            shadows,
            ..
        } => (radius, color, intensity, *shadows),
        _ => return,
    };
    let r = fx_units(*radius);
    if *color == Color::Clear || *intensity == 0 || r <= 0.0 || !visible(camera, rel, [r, r]) {
        return;
    }
    // A custom colour packs palette index 1 (`White`) and carries its colour in `light_colors` (rule 5).
    let (index, word) = match color {
        Color::Rgba(c) if c.a == 0 => return,
        Color::Rgba(c) => (1, c.packed()),
        c => (c.palette_index().unwrap_or(0), 0),
    };
    if word != 0 {
        out.light_colors.resize(out.lights.len(), 0);
        out.light_colors.push(word);
    }
    let shadow_bit = if shadows { SHADOW_LIGHT_BIT } else { 0 };
    out.lights.push(LightInstance {
        pos: rel,
        radius: r,
        packed: u32::from(index) | u32::from(*intensity) << 8 | shadow_bit,
    });
}

fn push_occluder(out: &mut Frame, rel: [f32; 2], shape: &OccluderShape) {
    let at = |p: &Vec2Fx| [rel[0] + fx_units(p.x), rel[1] + fx_units(p.y)];
    let mut push_edge = |a: [f32; 2], b: [f32; 2]| {
        if a == b {
            return;
        }
        if out.occluders.len() >= MAX_OCCLUDER_EDGES {
            out.occluders_overflowed = true;
            return;
        }
        out.occluders.push(OccluderEdge { a, b });
    };
    match shape {
        OccluderShape::Polygon(points) => {
            if points.len() == 2 {
                push_edge(at(&points[0]), at(&points[1]));
            } else if points.len() >= 3 {
                for i in 0..points.len() {
                    let a = at(&points[i]);
                    let b = at(&points[(i + 1) % points.len()]);
                    push_edge(a, b);
                }
            }
        }
        OccluderShape::Segments(segments) => {
            for [a, b] in segments {
                push_edge(at(a), at(b));
            }
        }
    }
}

fn push_target(camera: &Camera, out: &mut Frame, rel: [f32; 2], item: &DrawItem, angle: Angle) {
    let DrawItem::Target {
        half,
        source,
        flip_x,
        flip_y,
        tint,
        ..
    } = item
    else {
        return;
    };
    let half = [fx_units(half.x), fx_units(half.y)];
    if tint.a == 0 || !visible(camera, rel, [reach(half); 2]) {
        return;
    }
    let s = source.map_or([0.0, 0.0, 65535.0, 65535.0], |s| {
        let [x, y, w, h] = [s.x, s.y, s.w, s.h].map(f32::from);
        [x, y, x + w, y + h]
    });
    let flips = u32::from(*flip_x) | u32::from(*flip_y) << 1;
    let packed = (angle.bits() & 0xffff_0000) | flips;
    out.targets.push(TargetInstance {
        pos: rel,
        half,
        source: s,
        packed,
        tint: tint.packed(),
    });
}

/// Pushes the quad of one `DrawItem::Video` when the provider has its pixels: no provider, no pixels, a clear
/// tint or an off-camera item draws nothing, and the item is then omitted from the frame.
fn push_video(
    camera: &Camera,
    out: &mut Frame,
    rel: [f32; 2],
    item: &DrawItem,
    angle: Angle,
    videos: Option<&dyn VideoFrames>,
) {
    let DrawItem::Video {
        half,
        video,
        frame,
        source,
        flip_x,
        flip_y,
        tint,
        ..
    } = item
    else {
        return;
    };
    let half = [fx_units(half.x), fx_units(half.y)];
    if tint.a == 0 || !visible(camera, rel, [reach(half); 2]) {
        return;
    }
    let Some(videos) = videos else { return };
    if videos.frame(*video, *frame).is_none() {
        return;
    }
    let s = source.map_or([0.0, 0.0, 65535.0, 65535.0], |s| {
        let [x, y, w, h] = [s.x, s.y, s.w, s.h].map(f32::from);
        [x, y, x + w, y + h]
    });
    let flips = u32::from(*flip_x) | u32::from(*flip_y) << 1;
    let packed = (angle.bits() & 0xffff_0000) | flips;
    out.videos.push(VideoInstance {
        pos: rel,
        half,
        source: s,
        packed,
        tint: tint.packed(),
    });
}

/// The custom colour of a plain shape (`Rect`, `Circle`, `RectEx` or `Number`) in `Color::Rgba`, which is drawn by
/// `push_lowered_shape` instead of the shape pipelines (CL contract decision 3a: those draw without blending).
fn lowered_color(item: &DrawItem) -> Option<Rgba> {
    match item {
        DrawItem::Rect { color, .. }
        | DrawItem::Circle { color, .. }
        | DrawItem::RectEx { color, .. }
        | DrawItem::Number { color, .. } => match color {
            Color::Rgba(c) => Some(*c),
            _ => None,
        },
        _ => None,
    }
}

/// Draws a plain shape in a custom colour as fills: `Rect` as a rectangle, `Circle` as an ellipse at 15/16 of its
/// radius (the palette disc's drawn size), and `Number` as one rectangle per lit cell of the 3x5 digit font, laid out
/// as the digit quads are; `RectEx` becomes two mesh triangles turned as the shape pipeline turns its quad.
fn push_lowered_shape(
    camera: &Camera,
    out: &mut Frame,
    rel: [f32; 2],
    item: &DrawItem,
    color: Rgba,
    angle: Angle,
) {
    if color.a == 0 {
        return;
    }
    let mut fill = |at: [f32; 2], half: [f32; 2], ellipse: bool| {
        if half[0] <= 0.0 || half[1] <= 0.0 || !visible(camera, at, half) {
            return;
        }
        out.sprites.push(AtlasInstance {
            pos: at,
            half,
            rect: [color.packed(), u32::from(ellipse)],
            packed: FILL_BIT,
        });
    };
    match item {
        DrawItem::Rect { half, .. } => fill(rel, [fx_units(half.x), fx_units(half.y)], false),
        DrawItem::Circle { radius, .. } => {
            let r = fx_units(*radius) * 15.0 / 16.0;
            fill(rel, [r, r], true);
        }
        DrawItem::Number {
            value,
            digit_height,
            ..
        } => {
            let h = fx_units(*digit_height);
            let (digits, n) = decimal_digits(*value);
            let step = h * 0.8;
            let first = -step * (n - 1) as f32 / 2.0;
            let cell = h / 5.0;
            for (i, &d) in digits[..n].iter().enumerate() {
                let x = rel[0] + first + step * i as f32;
                for row in 0..5 {
                    for col in 0..3 {
                        if digit_cell(d, col, row) {
                            let at = [
                                x + (col as f32 - 1.0) * cell,
                                rel[1] + (2.0 - row as f32) * cell,
                            ];
                            fill(at, [cell / 2.0; 2], false);
                        }
                    }
                }
            }
        }
        DrawItem::RectEx { half, scale, .. } => {
            let half = scaled_half(half, scale);
            let r = reach(half);
            if half[0] <= 0.0 || half[1] <= 0.0 || !visible(camera, rel, [r, r]) {
                return;
            }
            // The top 16 bits of the binary angle, as the shape shader reads them.
            let a = (angle.bits() >> 16) as f32 * std::f32::consts::TAU / 65536.0;
            let (sn, cs) = a.sin_cos();
            let corner = |x: f32, y: f32| {
                let (lx, ly) = (x * half[0], y * half[1]);
                [rel[0] + lx * cs - ly * sn, rel[1] + lx * sn + ly * cs]
            };
            let c = [
                corner(-1.0, -1.0),
                corner(1.0, -1.0),
                corner(1.0, 1.0),
                corner(-1.0, 1.0),
            ];
            for k in [0, 1, 2, 0, 2, 3] {
                out.meshes.push(MeshVertex {
                    pos: c[k],
                    color: color.packed(),
                });
            }
        }
        _ => {}
    }
}

/// The palette index an atlas sprite or glyph packs for `color` and its colour word (CL contract rule 5: a custom
/// colour packs `White` and its `Rgba::packed`), or `None` when it draws nothing (`Clear`, or alpha 0).
fn atlas_tint(color: Color) -> Option<(u8, u32)> {
    match color {
        Color::Rgba(c) if c.a == 0 => None,
        Color::Rgba(c) => Some((1, c.packed())),
        c => c.palette_index().filter(|&n| n != 0).map(|n| (n, 0)),
    }
}

/// Records the colour word of the atlas instance about to be pushed; a palette word (0) needs no entry.
fn push_sprite_color(out: &mut Frame, word: u32) {
    if word != 0 {
        out.sprite_colors.resize(out.sprites.len(), 0);
        out.sprite_colors.push(word);
    }
}

/// Records where the normal map of the atlas sprite about to be pushed is (rule 14), when its image has one:
/// `source` (`[x, y, w, h]` within the frame `rect` of `sprite`'s `frame`) of the normal map's same frame. An
/// unmapped sprite needs no entry.
fn push_sprite_normal(
    out: &mut Frame,
    (sprite, frame): (game::SpriteId, u16),
    rect: game::AtlasRect,
    [sx, sy, w, h]: [u16; 4],
) {
    let atlas = sprite.atlas();
    let table = out.normals.get_or_insert_with(|| normal_table(atlas));
    let Some(n) = table.get(sprite.name()).and_then(|n| n.rect(frame)) else {
        return;
    };
    if [n.w, n.h] != [rect.w, rect.h] {
        return;
    }
    let pair = |a: u16, b: u16| u32::from(a) | u32::from(b) << 16;
    let entry = [pair(n.x + sx, n.y + sy), pair(w, h), u32::from(n.page), 1];
    out.sprite_normals.resize(out.sprites.len(), [0; 4]);
    out.sprite_normals.push(entry);
}

fn push_fill(camera: &Camera, out: &mut Frame, rel: [f32; 2], item: &DrawItem) {
    let DrawItem::Fill {
        half, shape, color, ..
    } = item
    else {
        return;
    };
    let half = [fx_units(half.x), fx_units(half.y)];
    if color.a == 0 || half[0] <= 0.0 || half[1] <= 0.0 || !visible(camera, rel, half) {
        return;
    }
    let shape = u32::from(*shape == game::FillShape::Ellipse);
    out.sprites.push(AtlasInstance {
        pos: rel,
        half,
        rect: [color.packed(), shape],
        packed: FILL_BIT,
    });
}

fn push_sprite(camera: &Camera, out: &mut Frame, rel: [f32; 2], item: &DrawItem, world: bool) {
    let (half, sprite, frame, source, flip_x, tint) = match item {
        DrawItem::Sprite {
            half,
            sprite,
            frame,
            flip_x,
            tint,
            ..
        } => (half, sprite, frame, None, flip_x, tint),
        DrawItem::SpriteRect {
            half,
            sprite,
            frame,
            source,
            flip_x,
            tint,
            ..
        } => (half, sprite, frame, Some(*source), flip_x, tint),
        _ => return,
    };
    let half = [fx_units(half.x), fx_units(half.y)];
    let Some((index, word)) = atlas_tint(*tint).filter(|_| visible(camera, rel, half)) else {
        return;
    };
    let atlas = *out.atlas.get_or_insert(sprite.atlas());
    let Some(r) = sprite
        .rect(*frame)
        .filter(|_| std::ptr::eq(atlas, sprite.atlas()))
    else {
        return;
    };
    // Clamp a source rectangle to the frame, then offset it into the frame's atlas rectangle.
    let (x, y, w, h) = match source {
        None => (r.x, r.y, r.w, r.h),
        Some(s) => {
            let sx = s.x.min(r.w);
            let sy = s.y.min(r.h);
            (
                r.x.saturating_add(sx),
                r.y.saturating_add(sy),
                s.w.min(r.w - sx),
                s.h.min(r.h - sy),
            )
        }
    };
    if w == 0 || h == 0 {
        return;
    }
    let pair = |a: u16, b: u16| u32::from(a) | u32::from(b) << 16;
    push_sprite_color(out, word);
    if world {
        push_sprite_normal(out, (*sprite, *frame), r, [x - r.x, y - r.y, w, h]);
    }
    out.sprites.push(AtlasInstance {
        pos: rel,
        half,
        rect: [pair(x, y), pair(w, h)],
        packed: u32::from(r.page) | u32::from(index) << 8 | u32::from(*flip_x) << 16,
    });
}

fn scaled_half(half: &Vec2Fx, scale: &Vec2Fx) -> [f32; 2] {
    [
        fx_units(Fx(half.x.mul(scale.x).0.abs())),
        fx_units(Fx(half.y.mul(scale.y).0.abs())),
    ]
}

fn reach(half: [f32; 2]) -> f32 {
    (half[0] * half[0] + half[1] * half[1]).sqrt()
}

fn push_rect_ex(camera: &Camera, out: &mut Frame, rel: [f32; 2], item: &DrawItem, angle: Angle) {
    let DrawItem::RectEx {
        half, scale, color, ..
    } = item
    else {
        return;
    };
    let half = scaled_half(half, scale);
    let r = reach(half);
    if *color == Color::Clear || !visible(camera, rel, [r, r]) {
        return;
    }
    out.shapes.push(SpriteInstance::transformed(
        rel,
        SpriteKind::Square as u8,
        color.palette_index().unwrap_or(0),
        [q4(half[0]), q4(half[1])],
        angle,
        false,
        false,
    ));
}

fn push_sprite_ex(
    camera: &Camera,
    out: &mut Frame,
    rel: [f32; 2],
    (item, world): (&DrawItem, bool),
    angle: Angle,
) {
    let DrawItem::SpriteEx {
        half,
        scale,
        sprite,
        frame,
        flip_x,
        flip_y,
        tint,
        ..
    } = item
    else {
        return;
    };
    let half = scaled_half(half, scale);
    let r = reach(half);
    let Some((index, word)) = atlas_tint(*tint).filter(|_| visible(camera, rel, [r, r])) else {
        return;
    };
    let atlas = *out.atlas.get_or_insert(sprite.atlas());
    let Some(rect) = sprite
        .rect(*frame)
        .filter(|_| std::ptr::eq(atlas, sprite.atlas()))
    else {
        return;
    };
    let pair = |a: u16, b: u16| u32::from(a) | u32::from(b) << 16;
    push_sprite_color(out, word);
    if world {
        push_sprite_normal(out, (*sprite, *frame), rect, [0, 0, rect.w, rect.h]);
    }
    out.sprites.push(AtlasInstance::transformed(
        rel,
        half,
        [pair(rect.x, rect.y), pair(rect.w, rect.h)],
        rect.page,
        index,
        angle,
        [*flip_x, *flip_y],
    ));
}

/// What the composer says, once, about text at `px` in `font` that could not draw (see `Frame::undrawn_text`).
pub fn undrawn_text_message(font: FontId, px: u16) -> String {
    match px {
        0 => "render: text at 0 px is not drawn; give it a size of at least 1 px".into(),
        px => format!(
            "render: text at {px} px is not drawn: the font {:?} is packed at no size",
            font.font().name
        ),
    }
}

/// Pushes one glyph instance per placed glyph of a text item whose text box anchor is at `rel` (y up). On screen,
/// glyph corners round to whole virtual pixels so the 1:1 glyph bitmaps stay sharp.
fn push_text(camera: &Camera, out: &mut Frame, rel: [f32; 2], snap: bool, item: &DrawItem) {
    let (text, font, px, color, align, max_width, effect) = match item {
        DrawItem::Text {
            text,
            font,
            px,
            color,
            align,
            max_width,
            ..
        } => (text, font, px, color, align, max_width, None),
        DrawItem::StyledText {
            text,
            font,
            px,
            color,
            align,
            max_width,
            effect,
            ..
        } => (text, font, px, color, align, max_width, Some(*effect)),
        _ => return,
    };
    if atlas_tint(*color).is_none() || *out.font.get_or_insert(*font) != *font {
        return;
    }
    // A size the font was not packed at draws from the nearest packed size, scaled by `k`.
    let Some((laid, size)) = font.scaled_layout(*px, text, *max_width, *align) else {
        if !out.undrawn_text.contains(&(*font, *px)) {
            out.undrawn_text.push((*font, *px));
        }
        return;
    };
    let k = f32::from(*px) / f32::from(size);
    let room = max_width.map_or(fx_units(laid.width) * k, fx_units);
    let left = rel[0]
        - match align {
            Align::Left => 0.0,
            Align::Center => room / 2.0,
            Align::Right => room,
        };
    let round = |v: f32| if snap { v.round() } else { v };
    // The effect's copies first, so the letters draw over them: offsets are right and down, and `rel` is y up.
    let mut passes = [([0.0f32; 2], *color); 9];
    let count = match effect {
        None => 0,
        Some(TextEffect::Shadow { color, offset }) => {
            passes[0] = ([f32::from(offset[0]), -f32::from(offset[1])], color);
            1
        }
        Some(TextEffect::Outline { color, width }) => {
            let w = f32::from(width);
            let rim = [
                [-1, -1],
                [0, -1],
                [1, -1],
                [-1, 0],
                [1, 0],
                [-1, 1],
                [0, 1],
                [1, 1],
            ];
            for (pass, [dx, dy]) in passes.iter_mut().zip(rim) {
                *pass = ([dx as f32 * w, dy as f32 * w], color);
            }
            8
        }
    };
    passes[count] = ([0.0; 2], *color);
    for &(shift, tint) in &passes[..=count] {
        let Some((index, word)) = atlas_tint(tint) else {
            continue;
        };
        for g in &laid.glyphs {
            let half = [g.width as f32 * k / 2.0, g.height as f32 * k / 2.0];
            let corner = [
                round(left + fx_units(g.x) * k) + shift[0],
                round(rel[1] - fx_units(g.y) * k) + shift[1],
            ];
            let center = [corner[0] + half[0], corner[1] - half[1]];
            if !visible(camera, center, half) {
                continue;
            }
            let pair = |a: u32, b: u32| (a & 0xffff) | (b & 0xffff) << 16;
            push_sprite_color(out, word);
            out.sprites.push(AtlasInstance {
                pos: center,
                half,
                rect: [pair(g.atlas[0], g.atlas[1]), pair(g.width, g.height)],
                packed: u32::from(index) << 8 | GLYPH_PAGE_BIT | u32::from(g.font),
            });
        }
    }
}

/// The linear light an ambient `level` gives under `scale`, 0 to 1: the light pass clears its buffer to this.
pub fn ambient_linear(level: u8, scale: AmbientScale) -> f64 {
    let s = f64::from(level) / 255.0;
    match scale {
        AmbientScale::Linear => s,
        AmbientScale::Perceptual if s <= 0.04045 => s / 12.92,
        AmbientScale::Perceptual => ((s + 0.055) / 1.055).powf(2.4),
    }
}
