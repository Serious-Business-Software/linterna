//! What a game asks the renderer to draw, and where to look.

use crate::prelude::*;
use crate::profile::{ScopeRecorder, ScopeRecorderInner, run_attached, run_scope};
use crate::render::{MaterialUse, TargetId};
use crate::text::{Align, FontId};
use alloc::collections::BTreeMap;
use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A colour: one of the engine's thirteen named palette entries, or any sRGB colour with alpha (`Color::Rgba`).
/// Palette colours draw exactly as they always have; in JSON they are their names (`"Yellow"`), and a custom colour
/// is `"#rrggbbaa"` (`"#rrggbb"` also reads, as opaque).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    Clear,
    White,
    Gray,
    Red,
    Orange,
    Yellow,
    Green,
    Cyan,
    Blue,
    Purple,
    Pink,
    Black,
    /// A dark slate between the background and `Gray`, for things remembered but not seen now.
    Dim,
    /// Any colour: sRGB bytes with straight alpha. An item in a colour whose alpha is 0 draws nothing.
    Rgba(Rgba),
}

/// The sRGB values the renderer draws each palette [`Color`] with, in its order (`Clear` is black, but never drawn).
pub const PALETTE_SRGB: [[u8; 3]; 13] = [
    [0, 0, 0],
    [255, 255, 255],
    [140, 140, 150],
    [230, 60, 60],
    [245, 150, 50],
    [245, 220, 70],
    [70, 200, 90],
    [60, 210, 230],
    [70, 110, 235],
    [160, 90, 220],
    [240, 130, 190],
    [10, 10, 12],
    [42, 47, 58],
];

/// The palette colours in palette order, with their JSON names.
const NAMED: [(Color, &str); 13] = [
    (Color::Clear, "Clear"),
    (Color::White, "White"),
    (Color::Gray, "Gray"),
    (Color::Red, "Red"),
    (Color::Orange, "Orange"),
    (Color::Yellow, "Yellow"),
    (Color::Green, "Green"),
    (Color::Cyan, "Cyan"),
    (Color::Blue, "Blue"),
    (Color::Purple, "Purple"),
    (Color::Pink, "Pink"),
    (Color::Black, "Black"),
    (Color::Dim, "Dim"),
];

impl Color {
    /// The palette entry this colour is (`Clear` 0 to `Dim` 12), or `None` for `Color::Rgba`.
    pub const fn palette_index(self) -> Option<u8> {
        Some(match self {
            Color::Clear => 0,
            Color::White => 1,
            Color::Gray => 2,
            Color::Red => 3,
            Color::Orange => 4,
            Color::Yellow => 5,
            Color::Green => 6,
            Color::Cyan => 7,
            Color::Blue => 8,
            Color::Purple => 9,
            Color::Pink => 10,
            Color::Black => 11,
            Color::Dim => 12,
            Color::Rgba(_) => return None,
        })
    }

    /// The colour the renderer draws this with: a palette entry opaque (`Clear` invisible), a custom colour as given.
    pub const fn rgba(self) -> Rgba {
        if let Color::Rgba(c) = self {
            return c;
        }
        match self.palette_index() {
            Some(0) | None => Rgba::new(0, 0, 0, 0),
            Some(n) => {
                let [r, g, b] = PALETTE_SRGB[n as usize];
                Rgba::rgb(r, g, b)
            }
        }
    }

    /// The sRGB value the renderer draws this colour with.
    pub const fn srgb(self) -> [u8; 3] {
        let c = self.rgba();
        [c.r, c.g, c.b]
    }

    /// This colour with `alpha` (255 is opaque); `Clear` stays invisible.
    pub const fn with_alpha(self, alpha: u8) -> Rgba {
        let [r, g, b] = self.srgb();
        let a = if matches!(self, Color::Clear) {
            0
        } else {
            alpha
        };
        Rgba { r, g, b, a }
    }
}

impl From<Rgba> for Color {
    fn from(c: Rgba) -> Color {
        Color::Rgba(c)
    }
}

const COLOR_FORMS: &str = "a palette colour name (Clear, White, Gray, Red, Orange, Yellow, Green, Cyan, Blue, Purple, \
     Pink, Black or Dim), \"#rrggbb\" or \"#rrggbbaa\"";

impl Serialize for Color {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self.palette_index() {
            Some(n) => s.serialize_unit_variant("Color", u32::from(n), NAMED[n as usize].1),
            None => {
                let c = self.rgba();
                let hex = format!("#{:02x}{:02x}{:02x}{:02x}", c.r, c.g, c.b, c.a);
                s.serialize_str(&hex)
            }
        }
    }
}

/// Reads `#rrggbb` or `#rrggbbaa`, either case.
fn parse_hex(text: &str) -> Option<Rgba> {
    let digits = text.strip_prefix('#')?;
    if !matches!(digits.len(), 6 | 8) || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).ok();
    let a = if digits.len() == 8 { byte(6)? } else { 255 };
    Some(Rgba::new(byte(0)?, byte(2)?, byte(4)?, a))
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Color, D::Error> {
        struct Visitor;
        impl serde::de::Visitor<'_> for Visitor {
            type Value = Color;
            fn expecting(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.write_str(COLOR_FORMS)
            }
            fn visit_str<E: serde::de::Error>(self, text: &str) -> Result<Color, E> {
                if let Some((color, _)) = NAMED.iter().find(|(_, name)| *name == text) {
                    return Ok(*color);
                }
                parse_hex(text)
                    .map(Color::Rgba)
                    .ok_or_else(|| E::custom(format!("{text:?} is not {COLOR_FORMS}")))
            }
        }
        d.deserialize_str(Visitor)
    }
}

impl JsonSchema for Color {
    fn schema_name() -> alloc::borrow::Cow<'static, str> {
        "Color".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        let names: Vec<&str> = NAMED.iter().map(|(_, name)| *name).collect();
        schemars::json_schema!({
            "description": "A palette colour name, or any colour as \"#rrggbb\" or \"#rrggbbaa\".",
            "anyOf": [
                {"type": "string", "enum": names},
                {"type": "string", "pattern": "^#([0-9a-fA-F]{6}|[0-9a-fA-F]{8})$"}
            ]
        })
    }
}

/// Any colour, with alpha: sRGB bytes and straight (not premultiplied) alpha, 255 opaque and 0 invisible.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Rgba {
        Rgba { r, g, b, a }
    }

    /// An opaque colour.
    pub const fn rgb(r: u8, g: u8, b: u8) -> Rgba {
        Rgba { r, g, b, a: 255 }
    }

    /// The same colour with `alpha`.
    pub const fn with_alpha(self, alpha: u8) -> Rgba {
        Rgba { a: alpha, ..self }
    }

    /// `r | g << 8 | b << 16 | a << 24`, the form the renderer passes to the GPU.
    pub const fn packed(self) -> u32 {
        self.r as u32 | (self.g as u32) << 8 | (self.b as u32) << 16 | (self.a as u32) << 24
    }
}

impl From<Color> for Rgba {
    fn from(color: Color) -> Rgba {
        color.rgba()
    }
}

/// What [`DrawItem::StyledText`] draws under its letters. Offsets and widths are in layout pixels (screen
/// pixels on the screen, world units in the world), with `x` to the right and `y` down.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum TextEffect {
    /// A copy of the text in `color`, moved by `offset`.
    Shadow { color: Color, offset: [i8; 2] },
    /// Copies of the text in `color` moved `width` pixels in each of the eight directions, so the letters have a
    /// rim (1 or 2 reads best; wider rims show gaps at the corners).
    Outline { color: Color, width: u8 },
}

/// The outline of a [`DrawItem::Fill`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum FillShape {
    /// The whole `half` box.
    #[default]
    Rect,
    /// The ellipse inside the `half` box (a circle when both halves match), with a smooth edge.
    Ellipse,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DrawItem {
    Rect {
        center: WorldPos,
        half: Vec2Fx,
        color: Color,
    },
    Circle {
        center: WorldPos,
        radius: Fx,
        color: Color,
    },
    /// A rect turned by `angle` and stretched by `scale` on each axis before the turn. `half` is
    /// the untransformed half extent.
    RectEx {
        center: WorldPos,
        half: Vec2Fx,
        angle: Angle,
        scale: Vec2Fx,
        color: Color,
    },
    /// `pos` is the centre of the digit run.
    Number {
        pos: WorldPos,
        value: u32,
        digit_height: Fx,
        color: Color,
    },
    /// Frame `frame` of a packed image (wrapping past the last frame), stretched to `half` on each side of `center`,
    /// mirrored left to right when `flip_x`, its colours multiplied by `tint` (`White` keeps them, `Clear` hides it).
    /// Items draw by `layer`, lowest first, then in list order; the plain shapes above are layer 0.
    Sprite {
        center: WorldPos,
        half: Vec2Fx,
        sprite: SpriteId,
        frame: u16,
        flip_x: bool,
        tint: Color,
        layer: i8,
    },
    /// Like `Sprite`, but samples only `source` of the frame, stretched to `half` on each side of
    /// `center`. A zero width or height samples nothing. Used by `game::nineslice` for panel pieces.
    SpriteRect {
        center: WorldPos,
        half: Vec2Fx,
        sprite: SpriteId,
        frame: u16,
        source: SourceRect,
        flip_x: bool,
        tint: Color,
        layer: i8,
    },
    /// Like `Sprite`, but turned by `angle` and stretched by `scale` on each axis before the turn.
    /// `half` is the untransformed half extent; both flips are applied after scale.
    SpriteEx {
        center: WorldPos,
        half: Vec2Fx,
        angle: Angle,
        scale: Vec2Fx,
        sprite: SpriteId,
        frame: u16,
        flip_x: bool,
        flip_y: bool,
        tint: Color,
        layer: i8,
    },
    /// `text` in `font` at `px` pixels, laid out by `game::text::layout` (wrapped at `max_width` when given). `pos`
    /// is the top of the text box and, by `align`, its left edge, centre or right edge; the box is `max_width` wide,
    /// or as wide as the widest line. One layout pixel is one unit in either space. Glyphs are never interpolated:
    /// only `pos` moves between ticks, and on screen every glyph lands on whole virtual pixels.
    Text {
        pos: WorldPos,
        text: String,
        font: FontId,
        px: u16,
        color: Color,
        align: Align,
        max_width: Option<Fx>,
        layer: i8,
    },
    /// [`DrawItem::Text`] with a drop shadow or an outline drawn under its letters, in the same layer.
    StyledText {
        pos: WorldPos,
        text: String,
        font: FontId,
        px: u16,
        color: Color,
        align: Align,
        max_width: Option<Fx>,
        layer: i8,
        effect: TextEffect,
    },
    /// A rectangle or ellipse filled with any colour, see-through when `color.a` is below 255, in either space.
    /// Fills draw by `layer` with sprites and text (lowest first, then in list order), so a translucent band can
    /// sit between a world and the text over it.
    Fill {
        center: WorldPos,
        half: Vec2Fx,
        shape: FillShape,
        color: Rgba,
        layer: i8,
    },
    /// A world light that adds `color` at `intensity` (255 is full) at `center`, fading smoothly to nothing
    /// at `radius`. Lights add up to full daylight and are ignored in screen space.
    Light {
        center: WorldPos,
        radius: Fx,
        color: Color,
        intensity: u8,
    },
    /// Like [`DrawItem::Light`], with `shadows` to opt into 2D cast shadows from [`DrawItem::Occluder`]
    /// items. When `shadows` is false, draws through the same unshadowed path as `Light`.
    LightEx {
        center: WorldPos,
        radius: Fx,
        color: Color,
        intensity: u8,
        shadows: bool,
    },
    /// A shadow-casting obstacle in world space: a closed convex polygon or a segment list whose vertices are
    /// offsets from `origin` in world units. Ignored in screen space.
    Occluder {
        origin: WorldPos,
        shape: OccluderShape,
    },
    /// A render target drawn like a sprite: `source` is in target pixels (`None` draws all of it), flipped,
    /// turned by `angle` and multiplied by `tint`, in `layer` with sprites. A target the plan does not declare
    /// draws nothing.
    Target {
        center: WorldPos,
        half: Vec2Fx,
        target: TargetId,
        source: Option<SourceRect>,
        angle: Angle,
        flip_x: bool,
        flip_y: bool,
        tint: Rgba,
        layer: i8,
    },
    /// One decoded video frame drawn like [`DrawItem::Target`] or a sprite: stretched to `half` on each side of
    /// `center`, sampling `source` in clip pixels (`None` draws the whole frame), turned by `angle`, flipped,
    /// tinted (straight alpha, as `Sprite`; `Clear` draws nothing), in `layer` with sprites and fills, in
    /// whichever [`Space`] the item is pushed with. A `frame` at or past the clip's frame count draws nothing
    /// and is reported as omitted; pass the playhead's frame, never a raw unfolded frame offset.
    Video {
        center: WorldPos,
        half: Vec2Fx,
        video: crate::video::VideoId,
        frame: u32,
        source: Option<SourceRect>,
        angle: Angle,
        flip_x: bool,
        flip_y: bool,
        tint: Rgba,
        layer: i8,
    },
    /// Filled triangles in world space: `indices` index `points`, which are offsets from `origin`,
    /// three per counterclockwise triangle. Drawn with fills by `layer`.
    Polygon {
        origin: WorldPos,
        points: Vec<Vec2Fx>,
        indices: Vec<u32>,
        color: Rgba,
        layer: i8,
    },
    /// A stroke `width` units wide along each ring (offsets from `origin`), with bevel joins, each
    /// ring closed back to its first point when its `closed` is set. One item strokes a filled
    /// shape's outer ring and every hole. Drawn with fills by `layer`.
    Polyline {
        origin: WorldPos,
        rings: Vec<StrokeRing>,
        width: Fx,
        color: Rgba,
        layer: i8,
    },
    /// Textured triangles: `points` are offsets from `origin` in world units, `uvs` are positions inside the
    /// frame's atlas rectangle (0 is its left or top edge, 65535 its right or bottom edge), `indices` three per
    /// triangle, either winding, never culled. Its colours are multiplied by `tint` (straight alpha, as `Sprite`);
    /// `Clear` draws nothing. Drawn with sprites and fills by `layer`. A mesh [`mesh_is_drawable`] refuses draws
    /// nothing, and a trailing index short of a whole triangle is ignored. Materials do not apply to meshes.
    Mesh {
        origin: WorldPos,
        sprite: SpriteId,
        frame: u16,
        points: Vec<Vec2Fx>,
        uvs: Vec<[u16; 2]>,
        indices: Vec<u16>,
        tint: Rgba,
        layer: i8,
    },
}

/// Whether a [`DrawItem::Mesh`] with these parts draws (rule 20 of the skeletal animation contract): one uv per
/// point and every index naming a point. An index count that is not a multiple of 3 still draws its whole
/// triangles.
pub fn mesh_is_drawable(points: &[Vec2Fx], uvs: &[[u16; 2]], indices: &[u16]) -> bool {
    uvs.len() == points.len() && indices.iter().all(|&i| usize::from(i) < points.len())
}

/// One run of a [`DrawItem::Polyline`] stroke.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StrokeRing {
    pub points: Vec<Vec2Fx>,
    pub closed: bool,
}

/// Geometry for a [`DrawItem::Occluder`]: vertices are offsets from the occluder's `origin` in world units.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OccluderShape {
    /// A closed convex polygon's vertices in order; each edge blocks shadow-casting lights.
    Polygon(Vec<Vec2Fx>),
    /// Independent line segments `[a, b]` blocking shadow-casting lights.
    Segments(Vec<[Vec2Fx; 2]>),
}

impl OccluderShape {
    /// A closed rectangle of half extents `half`, centred on the occluder's `origin`.
    pub fn rect(half: Vec2Fx) -> OccluderShape {
        OccluderShape::Polygon(vec![
            Vec2Fx::new(-half.x, -half.y),
            Vec2Fx::new(half.x, -half.y),
            Vec2Fx::new(half.x, half.y),
            Vec2Fx::new(-half.x, half.y),
        ])
    }
}

/// A rectangle inside one packed frame, in source pixels from the frame's top-left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceRect {
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
}

impl SourceRect {
    pub const fn new(x: u16, y: u16, w: u16, h: u16) -> SourceRect {
        SourceRect { x, y, w, h }
    }
}

/// Where a draw list entry is placed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Space {
    /// In the world, under the game's `View`.
    #[default]
    World,
    /// On a fixed `SCREEN_SIZE` virtual screen, one unit per virtual pixel, origin at the top left and y pointing
    /// down, scaled to the window with letterboxing. Screen items draw after (above) every world item.
    Screen,
}

/// The virtual screen size of `Space::Screen`, in units.
pub const SCREEN_SIZE: [i32; 2] = [1280, 720];

/// One packed frame: a rectangle of an atlas page, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtlasRect {
    pub page: u16,
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
}

impl AtlasRect {
    pub const fn new(page: u16, x: u16, y: u16, w: u16, h: u16) -> AtlasRect {
        AtlasRect { page, x, y, w, h }
    }
}

/// A named image: `frames` consecutive rectangles from `first`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtlasSprite {
    pub name: &'static str,
    pub first: u16,
    pub frames: u16,
}

impl AtlasSprite {
    pub const fn new(name: &'static str, first: u16, frames: u16) -> AtlasSprite {
        AtlasSprite {
            name,
            first,
            frames,
        }
    }
}

/// A game's packed images, generated by `cargo xtask assets`: PNG pages and the rectangle of every frame.
pub struct Atlas {
    pub pages: &'static [&'static [u8]],
    pub rects: &'static [AtlasRect],
    pub sprites: &'static [AtlasSprite],
}

/// Reusable sprite lookups for an immutable atlas. Build once when binding
/// the atlas to a scene or uploading it to a renderer.
#[derive(Debug)]
pub struct AtlasIndex {
    atlas: &'static Atlas,
    names: BTreeMap<&'static str, u16>,
    normals: Vec<Option<u16>>,
}
impl AtlasIndex {
    pub fn new(atlas: &'static Atlas) -> Self {
        let mut names = BTreeMap::new();
        for (i, s) in atlas.sprites.iter().enumerate() {
            names.entry(s.name).or_insert(i as u16);
        }
        let mut by_base = BTreeMap::new();
        for (i, s) in atlas.sprites.iter().enumerate() {
            if let Some(base) = s.name.strip_suffix("#normal") {
                by_base.entry(base).or_insert(i as u16);
            }
        }
        let normals = atlas
            .sprites
            .iter()
            .map(|s| by_base.get(s.name).copied())
            .collect();
        Self {
            atlas,
            names,
            normals,
        }
    }
    pub fn sprite(&self, name: &str) -> Option<SpriteId> {
        if name.contains('#') {
            return None;
        }
        Some(SpriteId::new(self.atlas, *self.names.get(name)?))
    }
    pub fn normal_of(&self, sprite: SpriteId) -> Option<SpriteId> {
        if !core::ptr::eq(self.atlas, sprite.atlas()) {
            return None;
        }
        let i = usize::from(sprite.index);
        if i >= self.normals.len() {
            return self.atlas.normal_of(sprite);
        }
        let normal = SpriteId::new(self.atlas, self.normals.get(i).copied().flatten()?);
        (sprite.frames() == normal.frames()).then_some(normal)
    }
}

impl Atlas {
    /// The image called `name` in the manifest. Names with `#` are the engine's own (a normal map is packed as
    /// `<name>#normal`), so they find nothing, and a game never draws a normal map by accident.
    pub fn sprite(&'static self, name: &str) -> Option<SpriteId> {
        if name.contains('#') {
            return None;
        }
        self.find(name)
    }

    /// The normal map of `sprite`, an image of this atlas: the image `<name>#normal` with the same frame count, or
    /// `None` when there is none, the counts differ, or `sprite` belongs to another atlas.
    pub fn normal_of(&'static self, sprite: SpriteId) -> Option<SpriteId> {
        if !core::ptr::eq(sprite.atlas(), self) {
            return None;
        }
        let normal = self.find(&format!("{}#normal", sprite.name()))?;
        (normal.frames() == sprite.frames()).then_some(normal)
    }

    fn find(&'static self, name: &str) -> Option<SpriteId> {
        let index = self.sprites.iter().position(|s| s.name == name)?;
        Some(SpriteId::new(self, index as u16))
    }
}

impl core::fmt::Debug for Atlas {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let (p, s) = (self.pages.len(), self.sprites.len());
        write!(f, "Atlas({p} pages, {s} sprites)")
    }
}

/// An image in a game's atlas. Two ids are equal when they name the same index of the same atlas.
#[derive(Clone, Copy)]
pub struct SpriteId {
    atlas: &'static Atlas,
    index: u16,
}

impl SpriteId {
    pub const fn new(atlas: &'static Atlas, index: u16) -> SpriteId {
        SpriteId { atlas, index }
    }

    pub fn atlas(self) -> &'static Atlas {
        self.atlas
    }

    fn entry(self) -> Option<&'static AtlasSprite> {
        self.atlas.sprites.get(usize::from(self.index))
    }

    /// The manifest name, or `""` for an index past the end of the atlas.
    pub fn name(self) -> &'static str {
        self.entry().map_or("", |s| s.name)
    }

    pub fn frames(self) -> u16 {
        self.entry().map_or(0, |s| s.frames)
    }

    /// The pixel size `[w, h]` of `frame`, counted modulo the frame count, as packed (`[0, 0]` for a broken id): to
    /// place or centre the image without hard-coding its size.
    pub fn size(self, frame: u16) -> [u16; 2] {
        self.rect(frame).map_or([0, 0], |r| [r.w, r.h])
    }

    /// The rectangle of `frame`, counted modulo the frame count; `None` for a broken id.
    pub fn rect(self, frame: u16) -> Option<AtlasRect> {
        let s = self.entry().filter(|s| s.frames > 0)?;
        let i = usize::from(s.first) + usize::from(frame % s.frames);
        self.atlas.rects.get(i).copied()
    }
}

impl PartialEq for SpriteId {
    fn eq(&self, other: &SpriteId) -> bool {
        core::ptr::eq(self.atlas, other.atlas) && self.index == other.index
    }
}

impl Eq for SpriteId {}

impl core::fmt::Debug for SpriteId {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "SpriteId({:?})", self.name())
    }
}

/// The camera a game wants: the point to centre on and the visible half height.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    pub center: WorldPos,
    pub half_height: Fx,
}

/// Hands out draw ids in blocks, in call order, so a game need not reserve id ranges by hand. Making the same calls
/// in the same order every tick gives every item the same id every tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DrawIds {
    next: u32,
}

impl DrawIds {
    /// Starts handing out ids at `first`.
    pub const fn new(first: u32) -> DrawIds {
        DrawIds { next: first }
    }

    /// One id.
    pub fn one(&mut self) -> u32 {
        self.take(1)
    }

    /// The first of `count` consecutive ids. Panics when fewer than `count` ids are left below `u32::MAX`.
    pub fn take(&mut self, count: u32) -> u32 {
        let first = self.next;
        self.next = first.checked_add(count).expect("no draw ids left");
        first
    }

    /// The id the next call will start at.
    pub const fn next_id(&self) -> u32 {
        self.next
    }

    /// A stable id for the item named `key`: the same every tick whatever else is drawn, so an item that comes and
    /// goes (blinking text, a banner, a puff) moves no other item's id, and the items around it keep blending from
    /// themselves. Use a key per item, prefixed with the game or system (`"hud/press_enter"`). Keyed ids always have
    /// the top bit ([`DrawIds::KEYED`]) set, so they never meet ids handed out in blocks below it; two keys can still
    /// share an id (about one pair in two billion), which [`DrawList::duplicate_ids`] would report.
    pub const fn keyed(key: &str) -> u32 {
        // 32-bit FNV-1a: fixed constants, so the id is the same on every platform and build.
        let bytes = key.as_bytes();
        let mut hash: u32 = 0x811c_9dc5;
        let mut i = 0;
        while i < bytes.len() {
            hash ^= bytes[i] as u32;
            hash = hash.wrapping_mul(0x0100_0193);
            i += 1;
        }
        hash | DrawIds::KEYED
    }

    /// The bit every [`DrawIds::keyed`] id has set.
    pub const KEYED: u32 = 1 << 31;
}

/// Items with a stable id (so the renderer can pair them across ticks to interpolate) and a `snap`
/// flag meaning "do not interpolate from the previous position" (a teleport), each in a `Space`.
///
/// The renderer pairs items by id, kind and space, so an id should appear once per space for each kind of item.
/// A repeat is kept (it draws, but may not interpolate), and `duplicate_ids` lists them, for example in a test.
#[derive(Default)]
pub struct DrawList {
    items: Vec<(u32, bool, DrawItem)>,
    spaces: Vec<Space>,
    /// The items drawn with a material, by index, in ascending order.
    materials: Vec<(usize, MaterialUse)>,
    /// The screen items drawn inside a clip, by index, in ascending order.
    clips: Vec<(usize, ClipRect)>,
    /// The items drawn with a blend mode other than `Alpha`, by index, in ascending order.
    blends: Vec<(usize, BlendMode)>,
    /// The sprites drawn with a flash colour, by index, in ascending order.
    flashes: Vec<(usize, Rgba)>,
    /// The first item that may leave the frame ([`DrawList::past_frame`]).
    past_frame: Option<usize>,
    /// The sprites that later pictures need ([`DrawList::prepare`]).
    prepared: Vec<SpriteId>,
    profiler: Option<Box<ScopeRecorderInner>>,
    // Opt-in scratch, never part of the draw stream or its clones.
    scratch: Option<Box<DrawScratch>>,
}

impl Clone for DrawList {
    fn clone(&self) -> Self {
        DrawList {
            items: self.items.clone(),
            spaces: self.spaces.clone(),
            materials: self.materials.clone(),
            clips: self.clips.clone(),
            blends: self.blends.clone(),
            flashes: self.flashes.clone(),
            past_frame: self.past_frame,
            prepared: self.prepared.clone(),
            profiler: None,
            scratch: None,
        }
    }

    /// As [`Clone::clone`], in the room this list already has.
    fn clone_from(&mut self, from: &Self) {
        self.items.clone_from(&from.items);
        self.spaces.clone_from(&from.spaces);
        self.materials.clone_from(&from.materials);
        self.clips.clone_from(&from.clips);
        self.blends.clone_from(&from.blends);
        self.flashes.clone_from(&from.flashes);
        self.past_frame = from.past_frame;
        self.prepared.clone_from(&from.prepared);
        self.profiler = None;
        self.scratch = None;
    }
}

impl PartialEq for DrawList {
    fn eq(&self, other: &Self) -> bool {
        self.items == other.items
            && self.spaces == other.spaces
            && self.materials == other.materials
            && self.clips == other.clips
            && self.blends == other.blends
            && self.flashes == other.flashes
            && self.past_frame == other.past_frame
            && self.prepared == other.prepared
    }
}

/// Shows the clips only when there are any, so a list without them prints as it did before clips existed.
impl core::fmt::Debug for DrawList {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let mut d = f.debug_struct("DrawList");
        d.field("items", &self.items)
            .field("spaces", &self.spaces)
            .field("materials", &self.materials);
        if !self.clips.is_empty() {
            d.field("clips", &self.clips);
        }
        if !self.blends.is_empty() {
            d.field("blends", &self.blends);
        }
        if !self.flashes.is_empty() {
            d.field("flashes", &self.flashes);
        }
        if let Some(from) = self.past_frame {
            d.field("past_frame", &from);
        }
        if !self.prepared.is_empty() {
            d.field("prepared", &self.prepared);
        }
        d.finish()
    }
}

/// How an item's colour combines with what is already drawn, its colour premultiplied by its alpha.
/// Choose one per item with [`DrawList::push_blended`]; an item drawn with a material keeps `Alpha`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub enum BlendMode {
    /// Over what is below, hiding it by the item's alpha.
    #[default]
    Alpha,
    /// Adds the item's colour to what is below (glows, sparks, light shafts).
    Add,
    /// Multiplies what is below by the item's colour where it covers (shadows, tinting).
    Multiply,
    /// Brightens what is below by the item's colour, never past white (`1 - (1 - a)(1 - b)`).
    Screen,
}

/// A screen-space rectangle in virtual pixels, `x` right and `y` down from the top-left: an item pushed with
/// [`DrawList::push_clipped`] draws only inside it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ClipRect {
    pub x: i16,
    pub y: i16,
    pub w: u16,
    pub h: u16,
}

impl ClipRect {
    pub const fn new(x: i16, y: i16, w: u16, h: u16) -> ClipRect {
        ClipRect { x, y, w, h }
    }
}

#[derive(Default)]
struct DrawScratch {
    lines: Vec<Vec<StrokeRing>>,
    labels: Vec<String>,
}

impl DrawList {
    /// Return storage for a single open polyline. On subsequent clears the
    /// list retains up to 16 small strokes, including temporarily hidden ones.
    pub fn open_line(&mut self, points: impl IntoIterator<Item = Vec2Fx>) -> Vec<StrokeRing> {
        let scratch = self.scratch.get_or_insert_with(Default::default);
        let mut rings = scratch.lines.pop().unwrap_or_else(|| {
            vec![StrokeRing {
                points: Vec::new(),
                closed: false,
            }]
        });
        rings[0].points.clear();
        rings[0].points.extend(points);
        rings
    }

    /// Format a label into storage from the previous frame. Pass the
    /// result to a text item. Large or unused buffers expire on clear.
    pub fn label(&mut self, value: core::fmt::Arguments<'_>) -> String {
        let scratch = self.scratch.get_or_insert_with(Default::default);
        let mut text = scratch.labels.pop().unwrap_or_default();
        text.clear();
        core::fmt::write(&mut text, value).expect("display failed while writing a label");
        text
    }

    pub fn clear(&mut self) {
        if let Some(scratch) = &mut self.scratch {
            // A temporarily hidden stroke can return many ticks later.
            // Retain spare buffers within the same count and capacity caps.
            // They sit below the most recent frame in the reuse stack.
            scratch.labels.clear();
            // Pop in drawing order so long strokes keep their own capacity.
            for (_, _, item) in self.items.iter_mut().rev() {
                if let DrawItem::Text { text, .. } = item
                    && scratch.labels.len() < 16
                    && text.capacity() <= 256
                {
                    scratch.labels.push(core::mem::take(text));
                }
                if let DrawItem::Polyline { rings, .. } = item
                    && scratch.lines.len() < 16
                    && rings.len() == 1
                    && rings.capacity() <= 4
                    && !rings[0].closed
                    && rings[0].points.capacity() <= 128
                {
                    scratch.lines.push(core::mem::take(rings));
                }
            }
        }
        self.items.clear();
        self.spaces.clear();
        self.materials.clear();
        self.clips.clear();
        self.blends.clear();
        self.flashes.clear();
        self.past_frame = None;
        self.prepared.clear();
    }

    /// Says that `sprite` will be drawn soon, in the order they will be needed. A renderer that reads images when they
    /// are first drawn, as the one for black and white displays does, reads a little of the first ones that it does not
    /// have with each picture, so that none of them takes long. Every other renderer has them all from the start.
    pub fn prepare(&mut self, sprite: SpriteId) {
        self.prepared.push(sprite);
    }

    /// What [`DrawList::prepare`] was told, in order.
    pub fn prepared(&self) -> &[SpriteId] {
        &self.prepared
    }

    /// From here on, until the list is cleared, screen items are the engine's own and show outside the game's frame
    /// too, whatever [`crate::Screen::bleed`] says: a phone's touch controls can be in the bars beside it. For the
    /// engine's hosts; a game that draws past its frame sets `bleed`.
    #[doc(hidden)]
    pub fn past_frame(&mut self) {
        self.past_frame.get_or_insert(self.items.len());
    }

    /// Whether item `index` was pushed after [`DrawList::past_frame`].
    #[doc(hidden)]
    pub fn is_past_frame(&self, index: usize) -> bool {
        self.past_frame.is_some_and(|from| index >= from)
    }

    /// Each space and id that more than one item of the same kind uses, once, in order of the first repeat.
    pub fn duplicate_ids(&self) -> Vec<(Space, u32)> {
        let mut seen: BTreeMap<_, Vec<_>> = BTreeMap::new();
        let mut out = Vec::new();
        for (i, (id, _, item)) in self.items.iter().enumerate() {
            let space = self.space(i);
            let kinds = seen.entry((space, *id)).or_default();
            let kind = core::mem::discriminant(item);
            if !kinds.contains(&kind) {
                kinds.push(kind);
            } else if !out.contains(&(space, *id)) {
                out.push((space, *id));
            }
        }
        out
    }

    /// Adds a world item.
    pub fn push(&mut self, id: u32, snap: bool, item: DrawItem) {
        self.push_in(Space::World, id, snap, item);
    }

    pub fn push_in(&mut self, space: Space, id: u32, snap: bool, item: DrawItem) {
        self.items.push((id, snap, item));
        self.spaces.push(space);
    }

    /// Adds an item drawn with `material`. Materials apply to sprites, sprite rects, transformed sprites, targets
    /// and fills; the renderer draws any other item plainly.
    pub fn push_material(
        &mut self,
        space: Space,
        id: u32,
        snap: bool,
        item: DrawItem,
        material: MaterialUse,
    ) {
        self.materials.push((self.items.len(), material));
        self.push_in(space, id, snap, item);
    }

    /// Adds a sprite drawn with `material` and then flashed as [`DrawList::push_flashed`] does: what the material
    /// returns moves toward `flash.rgb` by `flash.a`, keeping its alpha.
    pub fn push_material_flashed(
        &mut self,
        space: Space,
        id: u32,
        snap: bool,
        item: DrawItem,
        material: MaterialUse,
        flash: Rgba,
    ) {
        self.materials.push((self.items.len(), material));
        self.push_flashed(space, id, snap, item, flash);
    }

    /// The material of item `index`: `None` for a plain item or past the end.
    pub fn material(&self, index: usize) -> Option<MaterialUse> {
        let i = self.materials.binary_search_by_key(&index, |m| m.0).ok()?;
        Some(self.materials[i].1)
    }

    /// Adds a screen item drawn only inside `clip` (Fixed rule 19 of the UI toolkit contract). Clips are screen
    /// space only; every item pushed another way has none and draws as before.
    pub fn push_clipped(&mut self, id: u32, snap: bool, item: DrawItem, clip: ClipRect) {
        self.clips.push((self.items.len(), clip));
        self.push_in(Space::Screen, id, snap, item);
    }

    /// The clip of item `index`: `None` for an unclipped item, a world item or past the end.
    pub fn clip(&self, index: usize) -> Option<ClipRect> {
        if self.space(index) != Space::Screen {
            return None;
        }
        let i = self.clips.binary_search_by_key(&index, |c| c.0).ok()?;
        Some(self.clips[i].1)
    }

    /// Adds an item drawn with `blend` (see [`BlendMode`]) in `space`.
    pub fn push_blended(
        &mut self,
        space: Space,
        id: u32,
        snap: bool,
        item: DrawItem,
        blend: BlendMode,
    ) {
        if blend != BlendMode::Alpha {
            self.blends.push((self.items.len(), blend));
        }
        self.push_in(space, id, snap, item);
    }

    /// Adds a sprite (`Sprite`, `SpriteRect` or `SpriteEx`) drawn with a flash in `space`: after its tint, its
    /// colour moves toward `flash.rgb` by `flash.a` (0 keeps the sprite, 255 is solid `flash`), in linear light,
    /// keeping the sprite's own alpha, so a hit flash is `Rgba::rgb(255, 255, 255)`. A flash with alpha 0 is no
    /// flash, and any other item draws as if pushed plainly. For a sprite with a material, see
    /// [`DrawList::push_material_flashed`].
    pub fn push_flashed(&mut self, space: Space, id: u32, snap: bool, item: DrawItem, flash: Rgba) {
        if flash.a != 0 {
            self.flashes.push((self.items.len(), flash));
        }
        self.push_in(space, id, snap, item);
    }

    /// The flash of item `index`: `None` for an item pushed any other way or past the end.
    pub fn flash(&self, index: usize) -> Option<Rgba> {
        let i = self.flashes.binary_search_by_key(&index, |f| f.0).ok()?;
        Some(self.flashes[i].1)
    }

    /// The blend mode of item `index`: `Alpha` for an item pushed any other way or past the end.
    pub fn blend(&self, index: usize) -> BlendMode {
        let i = self.blends.binary_search_by_key(&index, |b| b.0);
        i.map_or(BlendMode::Alpha, |i| self.blends[i].1)
    }

    /// The space of item `index` (`World` past the end).
    pub fn space(&self, index: usize) -> Space {
        self.spaces.get(index).copied().unwrap_or_default()
    }

    pub fn items(&self) -> &[(u32, bool, DrawItem)] {
        &self.items
    }

    /// Marks a named section of `draw` for the runner's profiler. Without an attached recorder,
    /// this costs a single pointer check and records nothing.
    pub fn scope<R>(&mut self, name: &'static str, f: impl FnOnce(&mut Self) -> R) -> R {
        run_scope(self, |list| &mut list.profiler, name, f)
    }

    /// Runner-internal hook: attaches `recorder` while running `f`, then restores `recorder` even
    /// if `f` unwinds. Public only so the desktop and web runners can profile `Game::draw_with`.
    #[doc(hidden)]
    pub fn with_profiler<R>(
        &mut self,
        recorder: &mut ScopeRecorder,
        f: impl FnOnce(&mut Self) -> R,
    ) -> R {
        run_attached(self, |list| &mut list.profiler, recorder, f)
    }
}

#[test]
fn open_line_reuses_storage_without_carrying_vertices() {
    let mut list = DrawList::default();
    let rings = list.open_line([Vec2Fx::ZERO; 51]);
    let storage = rings[0].points.as_ptr();
    list.push(
        1,
        false,
        DrawItem::Polyline {
            origin: WorldPos::default(),
            rings,
            width: Fx::ONE,
            color: Rgba::rgb(0, 0, 0),
            layer: 0,
        },
    );
    let saved = list.clone();
    list.clear();
    assert_eq!(list, DrawList::default());
    let next = list.open_line([Vec2Fx::ZERO; 2]);
    assert_eq!(next[0].points.as_ptr(), storage);
    assert_eq!(next[0].points.len(), 2);
    assert!(!next[0].closed);
    assert!(
        matches!(&saved.items()[0].2,DrawItem::Polyline {rings,..} if rings[0].points.len()==51)
    );
}

#[test]
fn labels_reuse_capacity_without_stale_suffixes() {
    let mut list = DrawList::default();
    let text = list.label(format_args!("Score {}", 9999));
    let ptr = text.as_ptr();
    list.push(
        1,
        false,
        DrawItem::Text {
            pos: WorldPos::default(),
            text,
            font: FontId::DEFAULT,
            px: 12,
            color: Color::White,
            align: Align::Left,
            max_width: None,
            layer: 0,
        },
    );
    list.clear();
    let short = list.label(format_args!("{} m", 5));
    assert_eq!(short, "5 m");
    assert_eq!(short.as_ptr(), ptr);
}

#[test]
fn temporarily_hidden_line_keeps_its_buffer() {
    let mut list = DrawList::default();
    let rings = list.open_line([Vec2Fx::ZERO; 51]);
    let storage = rings[0].points.as_ptr();
    list.push(
        1,
        false,
        DrawItem::Polyline {
            origin: WorldPos::default(),
            rings,
            width: Fx::ONE,
            color: Rgba::rgb(0, 0, 0),
            layer: 0,
        },
    );
    list.clear();
    list.clear();
    assert_eq!(list.scratch.as_ref().unwrap().lines.len(), 1);
    assert_eq!(
        list.open_line([Vec2Fx::ZERO; 51])[0].points.as_ptr(),
        storage
    );
}
