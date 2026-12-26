//! A page of two bits a pixel draws the same pictures as the PNG with its pixels, and nothing of it is kept in memory.

mod atlas;

use atlas::{Art, atlas, place};
use game::one_bit::{BitPage, OneBit};
use game::{Atlas, BlendMode, Color, DrawItem, DrawList, Rgba, SourceRect, Space, SpriteId};
use render_mono::Renderer;

const SIZE: [i32; 2] = [100, 40];

fn speck(x: u16, y: u16) -> [u8; 2] {
    [[0, 255], [255, 255], [0, 0], [0, 255], [255, 255]]
        [usize::from((x * 7 + y * 3 + x * y / 5) % 5)]
}

/// The atlas of `sprite` with its page as two bits a pixel.
fn as_bits(sprite: SpriteId) -> &'static Atlas {
    let png = sprite.atlas();
    let mut reader = png::Decoder::new(png.pages[0]).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut pixels).unwrap();
    let page: &'static [u8] = BitPage::pack([info.width, info.height], &pixels)
        .unwrap()
        .leak();
    Box::leak(Box::new(Atlas {
        pages: vec![page].leak(),
        rects: png.rects,
        sprites: png.sprites,
    }))
}

/// A part of a frame, tinted, over a stretch of screen, and a turned frame.
fn scene(sprite: SpriteId, step: i32) -> DrawList {
    let mut list = DrawList::default();
    let grey = [255, 128][(step % 2) as usize];
    let part = DrawItem::SpriteRect {
        center: atlas::at(step * 5 - 50, step % 7),
        half: atlas::half(30 + step as u16, 20),
        sprite,
        frame: (step % 3) as u16,
        source: SourceRect::new(3, 2, 25, 9),
        flip_x: step % 4 > 1,
        tint: Color::Rgba(Rgba::new(grey, grey, grey, 255)),
        layer: 0,
    };
    list.push_blended(Space::Screen, 1, false, part, BlendMode::Alpha);
    let turned = DrawItem::SpriteEx {
        center: atlas::at(10, 3),
        half: atlas::half(37, 13),
        angle: fixed::Angle::from_degrees(step * 13),
        scale: fixed::Vec2Fx::new(fixed::Fx::ONE, fixed::Fx::ONE),
        sprite,
        frame: 1,
        flip_x: false,
        flip_y: true,
        tint: Color::White,
        layer: 0,
    };
    list.push(2, false, turned);
    list
}

#[test]
fn the_pictures_are_the_same_and_take_no_memory() {
    let sprites = atlas(&[Art::new([37, 13], 3, speck), Art::new([5, 4], 2, speck)]);
    let bits = as_bits(sprites);
    let mut renderers = [0; 2].map(|_| Renderer::new(SIZE.map(|v| v as u16), OneBit::PATTERN));
    for (index, frame) in [(0, 0), (0, 1), (0, 2), (1, 0), (1, 1)] {
        let from = [sprites.atlas(), bits].map(|atlas| SpriteId::new(atlas, index));
        for (renderer, sprite) in renderers.iter_mut().zip(from) {
            place(renderer, SIZE, sprite, frame);
        }
        assert_eq!(
            renderers[0].frame(),
            renderers[1].frame(),
            "{index} {frame}"
        );
    }
    for step in 0..40 {
        let from = [sprites.atlas(), bits].map(|atlas| SpriteId::new(atlas, 0));
        for (renderer, sprite) in renderers.iter_mut().zip(from) {
            atlas::draw(renderer, &scene(sprite, step));
        }
        assert_eq!(renderers[0].frame(), renderers[1].frame(), "{step}");
    }
    let memory = renderers.each_ref().map(|r| r.report().memory);
    assert!(memory[0] > 0);
    assert_eq!(memory[1], 0);
}

#[test]
fn a_page_that_is_cut_short_draws_nothing_and_says_so() {
    let whole = as_bits(atlas(&[Art::new([37, 13], 3, speck)]));
    let page = whole.pages[0];
    let cut = Box::leak(Box::new(Atlas {
        pages: vec![&page[..page.len() - 1]].leak(),
        rects: whole.rects,
        sprites: whole.sprites,
    }));
    let mut renderer = Renderer::new(SIZE.map(|v| v as u16), OneBit::PATTERN);
    place(&mut renderer, SIZE, SpriteId::new(cut, 0), 0);
    assert_eq!(renderer.report().found().count(), 1);
}
