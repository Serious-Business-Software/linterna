//! Atlases made in the test, from art given as brightness and alpha.
#![allow(dead_code)]

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, Space, SpriteId, View};
use render_mono::{Renderer, Scene};

/// One sprite: its size, its frames and the brightness and alpha of each pixel, the frames side by side.
pub struct Art {
    size: [u16; 2],
    frames: u16,
    pixel: fn(u16, u16) -> [u8; 2],
}

impl Art {
    pub fn new(size: [u16; 2], frames: u16, pixel: fn(u16, u16) -> [u8; 2]) -> Art {
        Art {
            size,
            frames,
            pixel,
        }
    }
}

/// Packs `art` on one page, a row of frames each, with a pixel of white around them, and gives the first sprite.
pub fn atlas(art: &[Art]) -> SpriteId {
    let w = art.iter().map(|a| a.size[0] * a.frames + 2).max().unwrap();
    let h: u16 = art.iter().map(|a| a.size[1] + 1).sum::<u16>() + 1;
    let mut page = vec![255; usize::from(w) * usize::from(h) * 4];
    let (mut rects, mut sprites, mut top) = (Vec::new(), Vec::new(), 1);
    for one in art {
        let [aw, ah] = one.size;
        sprites.push(AtlasSprite::new("art", rects.len() as u16, one.frames));
        rects.extend((0..one.frames).map(|f| AtlasRect::new(0, 1 + f * aw, top, aw, ah)));
        for (x, y) in (0..ah).flat_map(|y| (0..aw * one.frames).map(move |x| (x, y))) {
            let [light, alpha] = (one.pixel)(x, y);
            let at = (usize::from(top + y) * usize::from(w) + usize::from(x + 1)) * 4;
            page[at..at + 4].copy_from_slice(&[light, light, light, alpha]);
        }
        top += ah + 1;
    }
    let mut file = Vec::new();
    let mut png = png::Encoder::new(&mut file, u32::from(w), u32::from(h));
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    // Each row has the filter that suits it, so all five are read.
    png.set_adaptive_filter(png::AdaptiveFilterType::Adaptive);
    png.write_header().unwrap().write_image_data(&page).unwrap();
    let pages: Vec<&'static [u8]> = vec![file.leak()];
    let atlas = Box::leak(Box::new(Atlas {
        pages: pages.leak(),
        rects: rects.leak(),
        sprites: sprites.leak(),
    }));
    SpriteId::new(atlas, 0)
}

pub fn at(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

/// Half of a size in pixels.
pub fn half(w: u16, h: u16) -> Vec2Fx {
    Vec2Fx::new(Fx::ratio(w.into(), 2), Fx::ratio(h.into(), 2))
}

pub fn draw(renderer: &mut Renderer, list: &DrawList) {
    renderer.draw(&Scene {
        list,
        view: View {
            center: at(0, 0),
            half_height: Fx::from_int(16),
        },
        background: None,
    });
}

/// Draws a frame of `sprite` alone in the middle of a screen of `size`, at its own size.
pub fn place(renderer: &mut Renderer, size: [i32; 2], sprite: SpriteId, frame: u16) {
    let [w, h] = sprite.size(frame);
    let mut list = DrawList::default();
    let item = DrawItem::Sprite {
        center: at(size[0] / 2, size[1] / 2),
        half: half(w, h),
        sprite,
        frame,
        flip_x: false,
        tint: Color::White,
        layer: 0,
    };
    list.push_in(Space::Screen, 1, false, item);
    draw(renderer, &list);
}
