//! A frame to draw: shape and atlas sprite instances in batches that share a pipeline and a camera, ordered by space
//! (world, then screen), then layer, then list order.

use crate::draw_list::{fx_units, place, push_shape, visible};
use crate::instance::SpriteInstance;
use crate::present::Camera;
use bytemuck::{Pod, Zeroable};
use fixed::{Fx, WorldPos};
use game::{Atlas, Color, DrawItem, DrawList, SCREEN_SIZE, Space};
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
    /// `page | tint << 8 | flip_x << 16`.
    pub packed: u32,
}

/// Which pipeline draws a batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pipe {
    /// The generated, alpha-tested shapes (`SpriteInstance`).
    Shapes,
    /// The game's atlas sprites, alpha blended (`AtlasInstance`).
    Atlas,
}

/// A run of instances drawn with one pipeline and one camera: `range` indexes `Frame::shapes` or `Frame::sprites`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Batch {
    pub space: Space,
    pub pipe: Pipe,
    pub range: Range<u32>,
}

#[derive(Default)]
pub struct Frame {
    pub shapes: Vec<SpriteInstance>,
    pub sprites: Vec<AtlasInstance>,
    pub batches: Vec<Batch>,
    /// The atlas of the first sprite in the list. Sprites from any other atlas are skipped.
    pub atlas: Option<&'static Atlas>,
    order: Vec<(Space, i8, usize)>,
}

impl Frame {
    pub fn clear(&mut self) {
        self.shapes.clear();
        self.sprites.clear();
        self.batches.clear();
        self.atlas = None;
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
            Pipe::Shapes => self.shapes.len() as u32,
            Pipe::Atlas => self.sprites.len() as u32,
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

fn layer(item: &DrawItem) -> i8 {
    match item {
        DrawItem::Sprite { layer, .. } => *layer,
        _ => 0,
    }
}

/// Clears `out` and fills it with the visible items of `curr`, each moved from its match in `prev` by `t` (see
/// `build_draw_list`). World items use `camera`; screen items use `screen_camera`, with y pointing down.
pub fn build_frame(prev: &DrawList, curr: &DrawList, t: f32, camera: &Camera, out: &mut Frame) {
    out.clear();
    let screen = screen_camera();
    let mut order = std::mem::take(&mut out.order);
    order.clear();
    let items = curr.items().iter().enumerate();
    order.extend(items.map(|(i, e)| (curr.space(i), layer(&e.2), i)));
    order.sort_unstable();
    for &(space, _, i) in &order {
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
        let pipe = match item {
            DrawItem::Sprite { .. } => Pipe::Atlas,
            _ => Pipe::Shapes,
        };
        let start = out.len(pipe);
        match pipe {
            Pipe::Atlas => push_sprite(cam, out, rel, item),
            Pipe::Shapes => push_shape(cam, &mut out.shapes, rel, item),
        }
        let end = out.len(pipe);
        if end == start {
            continue;
        }
        match out.batches.last_mut() {
            Some(b) if b.space == space && b.pipe == pipe => b.range.end = end,
            _ => out.batches.push(Batch {
                space,
                pipe,
                range: start..end,
            }),
        }
    }
    out.order = order;
}

fn push_sprite(camera: &Camera, out: &mut Frame, rel: [f32; 2], item: &DrawItem) {
    let DrawItem::Sprite {
        half,
        sprite,
        frame,
        flip_x,
        tint,
        ..
    } = item
    else {
        return;
    };
    let half = [fx_units(half.x), fx_units(half.y)];
    if *tint == Color::Clear || !visible(camera, rel, half) {
        return;
    }
    let atlas = *out.atlas.get_or_insert(sprite.atlas());
    let Some(r) = sprite
        .rect(*frame)
        .filter(|_| std::ptr::eq(atlas, sprite.atlas()))
    else {
        return;
    };
    let pair = |a: u16, b: u16| u32::from(a) | u32::from(b) << 16;
    out.sprites.push(AtlasInstance {
        pos: rel,
        half,
        rect: [pair(r.x, r.y), pair(r.w, r.h)],
        packed: u32::from(r.page) | (*tint as u32) << 8 | u32::from(*flip_x) << 16,
    });
}
