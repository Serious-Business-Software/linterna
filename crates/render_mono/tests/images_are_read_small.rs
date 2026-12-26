//! Reading a game's images from its atlas: every kind of PNG a page may be, how much is kept, and broken pages.

mod atlas;

use atlas::{Art, atlas};
use game::one_bit::OneBit;
use game::{Atlas, AtlasRect, AtlasSprite, SpriteId};
use render_mono::{Kind, Renderer};

/// The memory a renderer takes to keep all of `sprite`.
fn kept(sprite: SpriteId) -> usize {
    let mut renderer = Renderer::new([32, 32], OneBit::PATTERN);
    renderer.warm(sprite);
    renderer.warm(sprite);
    atlas::place(&mut renderer, [32, 32], sprite, 0);
    assert_eq!(renderer.report().count(Kind::Image), 0);
    renderer.report().memory
}

#[test]
fn black_and_white_art_takes_two_bits_a_pixel_and_greys_two_bytes() {
    // 40 pixels take two words of 32, for what shows and for what is white.
    let clear = atlas(&[Art::new([40, 10], 1, |x, y| {
        [255 * u8::from(x > y), 255 * u8::from(x % 3 > 0)]
    })]);
    assert_eq!(kept(clear), 10 * 2 * 8);
    let grey = atlas(&[Art::new([40, 10], 1, |x, _| [x as u8 * 6, 255])]);
    assert_eq!(kept(grey), 40 * 10 * 2);
    // The grey under a clear pixel does not count, and every frame does.
    let hidden = atlas(&[Art::new([32, 4], 3, |_, _| [99, 0])]);
    assert_eq!(kept(hidden), 3 * 4 * 8);
}

#[test]
fn a_page_that_cannot_be_read_is_named_and_draws_nothing() {
    let good = atlas(&[Art::new([8, 8], 1, |_, _| [0, 255])]);
    let page = good.atlas().pages[0];
    let sprite = |pages: Vec<&'static [u8]>, rect| {
        let atlas = Box::leak(Box::new(Atlas {
            pages: pages.leak(),
            rects: vec![rect].leak(),
            sprites: vec![AtlasSprite::new("broken", 0, 1)].leak(),
        }));
        SpriteId::new(atlas, 0)
    };
    let whole = AtlasRect::new(0, 0, 0, 8, 8);
    let broken = [
        sprite(vec![&page[..page.len() / 2]], whole),
        sprite(vec![&page[..20]], whole),
        sprite(vec![b"not a picture"], whole),
        sprite(vec![b""], whole),
        sprite(vec![], whole),
        sprite(vec![page], AtlasRect::new(3, 0, 0, 8, 8)),
        sprite(vec![page], AtlasRect::new(0, 60000, 0, 8, 8)),
        SpriteId::new(good.atlas(), 9),
    ];
    for (i, sprite) in broken.into_iter().enumerate() {
        let mut renderer = Renderer::new([32, 32], OneBit::PATTERN);
        for _ in 0..2 {
            atlas::place(&mut renderer, [32, 32], sprite, 0);
            let found: Vec<_> = renderer.report().found().collect();
            assert_eq!(found, [(Kind::Image, 1)], "{i}");
            assert_eq!(renderer.report().memory, 0, "{i}");
        }
    }
}
