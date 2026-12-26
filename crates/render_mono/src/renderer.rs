//! Drawing one scene: the order items go in, and each kind's own way.

use crate::Frame;
use crate::canvas::{Canvas, Work};
use crate::image::Images;
use crate::ink::{Ink, NONE, Tones};
use crate::place::Place;
use crate::report::{Kind, Report};
use crate::shape::turned;
use crate::sprite::{Shade, Stamp};
use alloc::vec::Vec;
use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::one_bit::OneBit;
use game::{
    BlendMode, Color, DrawItem, DrawList, FillShape, Rgba, SourceRect, Space, SpriteId, View,
};

/// Everything one picture is made from.
#[derive(Clone, Copy, Debug)]
pub struct Scene<'a> {
    pub list: &'a DrawList,
    pub view: View,
    /// What is under everything; `None` is white.
    pub background: Option<Color>,
}

/// Draws scenes into one [`Frame`], keeping what it needs from one to the next.
pub struct Renderer {
    canvas: Canvas,
    tones: Tones,
    report: Report,
    order: Vec<(u16, u32)>,
    images: Images,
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

    /// Reads every frame of an image ahead of time, so the first picture with it is not slow.
    pub fn warm(&mut self, sprite: SpriteId) {
        self.images.read(sprite);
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
        order.extend(list.items().iter().enumerate().map(|(i, (.., item))| {
            let layer = (i16::from(layer(item)) + 128) as u16;
            (
                u16::from(list.space(i) == Space::Screen) << 8 | layer,
                i as u32,
            )
        }));
        order.sort_unstable();
        for &(_, i) in &order {
            let i = i as usize;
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
        self.report.memory = self.images.memory();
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
                self.sprite(to, (*sprite, *frame), None, *flip_x, *tint, how);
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
                self.sprite(to, (*sprite, *frame), Some(source), *flip_x, *tint, how);
            }
            DrawItem::Light { .. } | DrawItem::LightEx { .. } | DrawItem::Occluder { .. } => {
                self.report.add(Kind::Light);
            }
            DrawItem::Target { .. } => self.report.add(Kind::Target),
            DrawItem::Video { .. } => self.report.add(Kind::Video),
            _ => self.report.add(Kind::Item),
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
        flip_x: bool,
        tint: Color,
        how: &How,
    ) {
        let tint = tint.rgba();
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
            flip_x,
            shade: Shade::new(tint, how.flash),
            blend: how.blend,
        };
        self.canvas.stamp(&self.tones, &stamp, to);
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
