//! A game asks how big a sprite frame is and how much room a string takes, instead of hard-coding either.

use linterna::game::{Atlas, AtlasRect, AtlasSprite};
use linterna::prelude::*;

static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &[
        AtlasRect::new(0, 0, 0, 256, 64),
        AtlasRect::new(0, 0, 64, 48, 48),
        AtlasRect::new(0, 48, 64, 40, 44),
    ],
    sprites: &[
        AtlasSprite::new("logo", 0, 1),
        AtlasSprite::new("hero", 1, 2),
    ],
};

#[test]
fn a_sprite_frame_knows_its_size() {
    let (logo, hero) = (ATLAS.sprite("logo").unwrap(), ATLAS.sprite("hero").unwrap());
    assert_eq!(logo.size(0), [256, 64]);
    assert_eq!(hero.size(0), [48, 48]);
    assert_eq!(hero.size(1), [40, 44]);
    assert_eq!(
        hero.size(3),
        [40, 44],
        "frames count modulo the frame count"
    );
    assert_eq!(SpriteId::new(&ATLAS, 9).size(0), [0, 0]);
}

#[test]
fn a_string_knows_its_size() {
    let font = FontId::DEFAULT;
    let [w, h] = font.measure(24, "EMBER").unwrap();
    let laid = font.layout(24, "EMBER", None, Default::default()).unwrap();
    assert_eq!([w, h], [laid.width, laid.height]);
    assert!(w > Fx::ZERO && h > Fx::ZERO);
    let [wide, _] = font.measure(24, "EMBER EMBER").unwrap();
    assert!(wide > w + w, "longer text is wider");
    let [big, _] = font.measure(48, "EMBER").unwrap();
    assert!(big > w, "bigger text is wider");
    let [two, tall] = font.measure(24, "EMBER\nPIP").unwrap();
    assert_eq!((two, tall), (w, h + h), "the widest line, two lines high");
    assert_eq!(font.measure(25, "EMBER"), None, "no 25 px size is packed");
}
