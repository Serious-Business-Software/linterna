//! Drawing one scene: the order items go in, and each kind's own way.

use crate::Frame;
use crate::canvas::{Canvas, Work};
use crate::image::Images;
use crate::ink::{Ink, NONE, Tones};
use crate::place::Place;
use crate::report::{Kind, Report};
use crate::shape::{Point, turned};
use crate::sprite::{Shade, Stamp};
use crate::text::{Fonts, Words};
use alloc::vec::Vec;
use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::one_bit::OneBit;
use game::text::FontId;
use game::{
    BlendMode, Color, DrawItem, DrawList, FillShape, Rgba, SourceRect, Space, SpriteId, View,
    mesh_is_drawable,
};

/// Everything one picture is made from.
#[derive(Clone, Copy, Debug)]
pub struct Scene<'a> {
    pub list: &'a DrawList,
    pub view: View,
    /// What is under everything; `None` is white.
    pub background: Option<Color>,
}

/// The pixels of atlas pages read with one picture for the ones to come.
const AHEAD: u32 = 4096;

/// Draws scenes into one [`Frame`], keeping what it needs from one to the next.
pub struct Renderer {
    canvas: Canvas,
    tones: Tones,
    report: Report,
    order: Vec<(u16, u32)>,
    images: Images,
    fonts: Fonts,
}

/// How an item is placed and blended.
struct How {
    place: Place,
    blend: BlendMode,
    flash: Option<Rgba>,
}

impl Renderer {
    /// A renderer of pictures of `size` pixels.
    pub fn new(size: [u16; 2], look: OneBit) -> Renderer {
        Renderer {
            canvas: Canvas::new(size),
            tones: Tones::new(look),
            report: Report::default(),
            order: Vec::new(),
            images: Images::default(),
            fonts: Fonts::default(),
        }
    }

    /// The last picture drawn, white before the first.
    pub fn frame(&self) -> &Frame {
        &self.canvas.frame
    }

    /// What the last picture leaves out.
    pub fn report(&self) -> &Report {
        &self.report
    }

    /// How much drawing the last picture took.
    pub fn work(&self) -> Work {
        self.canvas.work
    }

    /// Reads every frame of an image ahead of time, so the first picture with it is not slow. A game asks with
    /// [`DrawList::prepare`] instead, and it is read a little with each picture.
    pub fn warm(&mut self, sprite: SpriteId) {
        self.images.read(sprite, &mut { u32::MAX });
    }

    /// Reads the letters of a font and its fallbacks ahead of time.
    pub fn warm_font(&mut self, font: FontId) {
        self.fonts.read(font);
    }

    /// Draws `scene`: the world, then the screen, each by layer and then in list order.
    pub fn draw(&mut self, scene: &Scene) -> &Frame {
        self.report = Report::default();
        self.canvas.clip_to(None);
        let under = scene.background.unwrap_or(Color::White).with_alpha(255);
        if let Some(ink) = Ink::new(&self.tones, under, BlendMode::Alpha, [0; 2]) {
            self.canvas.rect(self.canvas.clip, &ink);
        }
        self.canvas.work = Work::default();

        let (list, size) = (scene.list, self.canvas.frame.size());
        let places = [Place::world(&scene.view, size), Place::screen()];
        let mut order = core::mem::take(&mut self.order);
        order.clear();
        let keys = list.items().iter().enumerate().map(|(i, (.., item))| {
            let layer = (i16::from(layer(item)) + 128) as u16;
            (
                u16::from(list.space(i) == Space::Screen) << 8 | layer,
                i as u32,
            )
        });
        // Space and layer are the primary key. The original index breaks
        // ties, so a monotone stream already has the exact drawing order.
        let ordered = keys.clone().is_sorted();
        if !ordered {
            order.extend(keys);
            order.sort_unstable();
        }
        let direct = if ordered { list.items().len() } else { 0 };
        for i in (0..direct).chain(order.iter().map(|&(_, i)| i as usize)) {
            let clip = list.clip(i).map(|c| {
                let [x, y] = [c.x, c.y].map(i32::from);
                [x, y, x + i32::from(c.w), y + i32::from(c.h)]
            });
            self.canvas.clip_to(clip);
            let how = How {
                place: places[usize::from(list.space(i) == Space::Screen)],
                blend: list.blend(i),
                flash: list.flash(i),
            };
            if list.material(i).is_some() {
                self.report.add(Kind::Material);
            }
            let before = self.canvas.work.spans;
            self.item(&list.items()[i].2, &how);
            self.canvas.work.items += u32::from(self.canvas.work.spans > before);
        }
        self.order = order;
        let mut most = AHEAD;
        for sprite in list.prepared() {
            if !self.images.read(*sprite, &mut most) {
                break;
            }
        }
        self.report.memory = self.images.memory() + self.fonts.memory();
        &self.canvas.frame
    }

    fn item(&mut self, item: &DrawItem, how: &How) {
        match item {
            DrawItem::Rect {
                center,
                half,
                color,
            } => self.block(center, *half, color.rgba(), how),
            DrawItem::Fill {
                center,
                half,
                shape: FillShape::Rect,
                color,
                ..
            } => self.block(center, *half, *color, how),
            DrawItem::Fill {
                center,
                half,
                color,
                ..
            } => self.disc(center, *half, *color, how),
            DrawItem::Circle {
                center,
                radius,
                color,
            } => self.disc(center, Vec2Fx::new(*radius, *radius), color.rgba(), how),
            DrawItem::RectEx {
                center,
                half,
                angle,
                scale,
                color,
            } => {
                let whole = Vec2Fx::new(half.x.mul(scale.x).abs(), half.y.mul(scale.y).abs());
                if *angle == Angle::ZERO {
                    self.block(center, whole, color.rgba(), how);
                } else if let Some(ink) = self.ink(color.rgba(), how) {
                    let corners = turned(&how.place, center, *half, *scale, *angle);
                    self.canvas.convex(&corners, &ink);
                }
            }
            DrawItem::Number {
                pos,
                value,
                digit_height,
                color,
            } => {
                if let Some(ink) = self.ink(color.rgba(), how) {
                    let canvas = &mut self.canvas;
                    canvas.number(&how.place, pos, *value, *digit_height, &ink);
                }
            }
            DrawItem::Polygon {
                origin,
                points,
                indices,
                color,
                ..
            } => {
                let Some(ink) = self.ink(*color, how) else {
                    return;
                };
                for corners in indices.chunks_exact(3) {
                    let point = |k: usize| points.get(corners[k] as usize);
                    if let [Some(a), Some(b), Some(c)] = [0, 1, 2].map(point) {
                        let at = [a, b, c].map(|p| how.place.fine(origin, *p));
                        self.canvas.convex(&at, &ink);
                    }
                }
            }
            DrawItem::Polyline {
                origin,
                rings,
                width,
                color,
                ..
            } => {
                let Some(ink) = self.ink(*color, how).filter(|_| *width > Fx::ZERO) else {
                    return;
                };
                for ring in rings {
                    self.canvas.stroke(&how.place, origin, ring, *width, &ink);
                }
            }
            DrawItem::Sprite {
                center,
                half,
                sprite,
                frame,
                flip_x,
                tint,
                ..
            } => {
                let to = how.place.rect(center, *half);
                self.sprite(
                    to,
                    (*sprite, *frame),
                    None,
                    [*flip_x, false],
                    tint.rgba(),
                    how,
                );
            }
            DrawItem::SpriteRect {
                center,
                half,
                sprite,
                frame,
                source,
                flip_x,
                tint,
                ..
            } => {
                let to = how.place.rect(center, *half);
                self.sprite(
                    to,
                    (*sprite, *frame),
                    Some(source),
                    [*flip_x, false],
                    tint.rgba(),
                    how,
                );
            }
            DrawItem::SpriteEx {
                center,
                half,
                angle,
                scale,
                sprite,
                frame,
                flip_x,
                flip_y,
                tint,
                ..
            } => {
                let half_turn = *angle == Angle::HALF_TURN;
                let flip = [*flip_x ^ half_turn, *flip_y ^ half_turn];
                if *angle == Angle::ZERO || half_turn {
                    let whole = Vec2Fx::new(half.x.mul(scale.x).abs(), half.y.mul(scale.y).abs());
                    let to = how.place.rect(center, whole);
                    return self.sprite(to, (*sprite, *frame), None, flip, tint.rgba(), how);
                }
                let at = turned(&how.place, center, *half, *scale, *angle);
                let end = |flip: bool| if flip { [u16::MAX, 0] } else { [0, u16::MAX] };
                let ([left, right], [top, bottom]) = (end(*flip_x), end(*flip_y));
                let uv = [[left, top], [right, top], [left, bottom]];
                let tie = ([at[0], at[1], at[3]], uv);
                self.cover(&at, tie, (*sprite, *frame), tint.rgba(), center, how);
            }
            DrawItem::Mesh {
                origin,
                sprite,
                frame,
                points,
                uvs,
                indices,
                tint,
                ..
            } if mesh_is_drawable(points, uvs, indices) => {
                for corners in indices.chunks_exact(3) {
                    let [a, b, c] = [0, 1, 2].map(|k| usize::from(corners[k]));
                    let at = [a, b, c].map(|i| how.place.fine(origin, points[i]));
                    let tie = (at, [uvs[a], uvs[b], uvs[c]]);
                    self.cover(&at, tie, (*sprite, *frame), *tint, origin, how);
                }
            }
            DrawItem::Mesh { .. } => {}
            DrawItem::Text {
                pos,
                text,
                font,
                px,
                color,
                align,
                max_width,
                ..
            } => self.words(
                Words {
                    pos,
                    text,
                    font: *font,
                    px: *px,
                    color: color.rgba(),
                    align: *align,
                    max_width: *max_width,
                    effect: None,
                },
                how,
            ),
            DrawItem::StyledText {
                pos,
                text,
                font,
                px,
                color,
                align,
                max_width,
                effect,
                ..
            } => self.words(
                Words {
                    pos,
                    text,
                    font: *font,
                    px: *px,
                    color: color.rgba(),
                    align: *align,
                    max_width: *max_width,
                    effect: Some(*effect),
                },
                how,
            ),
            DrawItem::Light { .. } | DrawItem::LightEx { .. } | DrawItem::Occluder { .. } => {
                self.report.add(Kind::Light);
            }
            DrawItem::Target { .. } => self.report.add(Kind::Target),
            DrawItem::Video { .. } => self.report.add(Kind::Video),
        }
    }

    /// The ink of a shape, whose pattern stays still in its space.
    fn ink(&self, color: Rgba, how: &How) -> Option<Ink> {
        Ink::new(&self.tones, color, how.blend, how.place.anchor())
    }

    fn block(&mut self, center: &WorldPos, half: Vec2Fx, color: Rgba, how: &How) {
        if let Some(ink) = self.ink(color, how) {
            self.canvas.rect(how.place.rect(center, half), &ink);
        }
    }

    fn sprite(
        &mut self,
        to: [i32; 4],
        (sprite, frame): (SpriteId, u16),
        source: Option<&SourceRect>,
        flip: [bool; 2],
        tint: Rgba,
        how: &How,
    ) {
        if tint.a <= NONE {
            return;
        }
        let Some(image) = self.images.get(sprite, frame) else {
            return self.report.add(Kind::Image);
        };
        let [w, h] = image.size;
        let part = source.map_or([0, 0, w, h], |s| {
            let [x, y, sw, sh] = [s.x, s.y, s.w, s.h].map(i32::from);
            let (x, y) = (x.min(w), y.min(h));
            [x, y, sw.min(w - x), sh.min(h - y)]
        });
        let stamp = Stamp {
            image,
            from: part,
            flip,
            shade: Shade::new(tint, how.flash),
            blend: how.blend,
        };
        self.canvas.stamp(&self.tones, &stamp, to);
    }

    /// Lays an image over a convex shape: `tie` is three points of it with the place in the image each shows, from 0 to
    /// 65535 across and down. The pattern stays on `middle`, so it is still while the shape turns.
    fn cover(
        &mut self,
        shape: &[Point],
        tie: ([Point; 3], [[u16; 2]; 3]),
        (sprite, frame): (SpriteId, u16),
        tint: Rgba,
        middle: &WorldPos,
        how: &How,
    ) {
        if tint.a <= NONE {
            return;
        }
        let Some(image) = self.images.get(sprite, frame) else {
            return self.report.add(Kind::Image);
        };
        let texel = |uv: [u16; 2]| {
            [0, 1].map(|k| i64::from(uv[k]) * i64::from(image.size[k]) * 65536 / 65535)
        };
        let stamp = Stamp {
            image,
            from: [0; 4],
            flip: [false; 2],
            shade: Shade::new(tint, how.flash),
            blend: how.blend,
        };
        let anchor = [0, 1].map(|axis| how.place.edge(axis, middle, 0));
        let tie = (tie.0, tie.1.map(texel));
        self.canvas.cover(&self.tones, &stamp, shape, tie, anchor);
    }

    fn words(&mut self, words: Words, how: &How) {
        let canvas = &mut self.canvas;
        if !canvas.words(&mut self.fonts, &how.place, &words, how.blend) {
            self.report.add(Kind::Text);
        }
    }

    fn disc(&mut self, center: &WorldPos, half: Vec2Fx, color: Rgba, how: &How) {
        if let Some(ink) = self.ink(color, how) {
            self.canvas.ellipse(how.place.rect(center, half), &ink);
        }
    }
}

/// The layer an item draws in; the kinds without one are in layer 0.
fn layer(item: &DrawItem) -> i8 {
    match item {
        DrawItem::Sprite { layer, .. }
        | DrawItem::SpriteRect { layer, .. }
        | DrawItem::SpriteEx { layer, .. }
        | DrawItem::Text { layer, .. }
        | DrawItem::StyledText { layer, .. }
        | DrawItem::Fill { layer, .. }
        | DrawItem::Polygon { layer, .. }
        | DrawItem::Polyline { layer, .. }
        | DrawItem::Mesh { layer, .. } => *layer,
        _ => 0,
    }
}
