//! A page of images is unpacked once for all of them, and a game can have it unpacked a little with each picture.

mod atlas;

use atlas::{Art, atlas, draw, place};
use game::one_bit::OneBit;
use game::{DrawList, SpriteId};
use render_mono::Renderer;

fn speck(x: u16, y: u16) -> [u8; 2] {
    [
        255 * u8::from((x * 3 + y) % 5 > 1),
        255 * u8::from(!(x + y * 7).is_multiple_of(11)),
    ]
}

/// Black and white at the top and grey lower down, one pixel almost white.
fn late_grey(x: u16, y: u16) -> [u8; 2] {
    match (x, y) {
        (3, 2) => [250, 255],
        (_, 30..) => [(x * 7 % 256) as u8, 200],
        _ => speck(x, y),
    }
}

fn sprites() -> [SpriteId; 3] {
    let arts = [([150, 60], 4), ([90, 40], 6), ([20, 50], 5)];
    let art = |k: usize| Art::new(arts[k].0, arts[k].1, if k == 1 { late_grey } else { speck });
    let first = atlas(&[0, 1, 2].map(art));
    [0, 1, 2].map(|index| SpriteId::new(first.atlas(), index))
}

fn renderer() -> Renderer {
    Renderer::new([160, 64], OneBit::PATTERN)
}

#[test]
fn one_sprite_brings_its_whole_page() {
    let [first, ..] = sprites();
    let mut renderer = renderer();
    place(&mut renderer, [160, 64], first, 0);
    let whole = 4 * 60 * 5 * 8 + 6 * 90 * 40 * 2 + 5 * 50 * 8;
    assert_eq!(renderer.report().memory, whole);
}

#[test]
fn a_page_asked_for_is_ready_after_some_pictures_and_never_before() {
    let sprites = sprites();
    let mut ahead = renderer();
    let mut list = DrawList::default();
    list.prepare(sprites[2]);
    list.prepare(sprites[0]);
    let mut pictures = 0;
    while ahead.report().memory == 0 {
        draw(&mut ahead, &list);
        pictures += 1;
    }
    // 602 by 154 pixels, the space around the images included.
    assert!((15..40).contains(&pictures), "{pictures}");
    let mut at_once = renderer();
    for sprite in sprites {
        for frame in 0..sprite.frames() {
            for renderer in [&mut ahead, &mut at_once] {
                place(renderer, [160, 64], sprite, frame);
            }
            assert_eq!(ahead.frame(), at_once.frame(), "{sprite:?} {frame}");
        }
    }
}

#[test]
fn a_picture_that_cannot_wait_finishes_the_page() {
    let [_, sprite, _] = sprites();
    let (mut ahead, mut at_once) = (renderer(), renderer());
    let mut list = DrawList::default();
    list.prepare(sprite);
    draw(&mut ahead, &list);
    assert_eq!(ahead.report().memory, 0);
    for renderer in [&mut ahead, &mut at_once] {
        place(renderer, [160, 64], sprite, 5);
    }
    assert_eq!(ahead.frame(), at_once.frame());
    assert_eq!(ahead.report().memory, at_once.report().memory);
    list.clear();
    assert!(list.prepared().is_empty());
}
