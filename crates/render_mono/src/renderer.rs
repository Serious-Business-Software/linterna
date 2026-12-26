//! Drawing one scene: the order items go in, and each kind's own way.

use crate::Frame;
use crate::canvas::{Canvas, Work};
use crate::ink::{Ink, Tones};
use crate::place::Place;
use crate::report::{Kind, Report};
use alloc::vec::Vec;
use fixed::{Vec2Fx, WorldPos};
use game::one_bit::OneBit;
use game::{BlendMode, Color, DrawItem, DrawList, FillShape, Rgba, Space, View};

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
}

/// How an item is placed and blended.
struct How {
    place: Place,
    blend: BlendMode,
}

impl Renderer {
    /// A renderer of pictures of `size` pixels.
    pub fn new(size: [u16; 2], look: OneBit) -> Renderer {
        Renderer {
            canvas: Canvas::new(size),
            tones: Tones::new(look),
            report: Report::default(),
            order: Vec::new(),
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
            };
            let before = self.canvas.work.spans;
            self.item(&list.items()[i].2, &how);
            self.canvas.work.items += u32::from(self.canvas.work.spans > before);
        }
        self.order = order;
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
            DrawItem::Light { .. } | DrawItem::LightEx { .. } | DrawItem::Occluder { .. } => {
                self.report.add(Kind::Light);
            }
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
