//! Transformed rect and sprite items keep an angle, a per-axis scale; sprites also keep both flip flags.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::{Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, SpriteId};

static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &[AtlasRect::new(0, 1, 1, 8, 8)],
    sprites: &[AtlasSprite::new("box", 0, 1)],
};

const BOX: SpriteId = SpriteId::new(&ATLAS, 0);

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

#[test]
fn transformed_rects_and_sprites_keep_their_transform_fields() {
    let half = Vec2Fx::new(Fx::from_int(2), Fx::ONE);
    let scale = Vec2Fx::new(Fx::from_int(3), Fx(3 << 15));
    let rect = DrawItem::RectEx {
        center: pos(4, -2),
        half,
        angle: Angle::QUARTER_TURN,
        scale,
        color: Color::Cyan,
    };
    let sprite = DrawItem::SpriteEx {
        center: pos(-1, 3),
        half,
        angle: Angle(1234),
        scale,
        sprite: BOX,
        frame: 7,
        flip_x: false,
        flip_y: true,
        tint: Color::Pink,
        layer: -3,
    };
    let mut list = DrawList::default();
    list.push(1, false, rect.clone());
    list.push(2, true, sprite.clone());
    assert_eq!(list.items()[0].2, rect);
    assert_eq!(list.items()[1].2, sprite);
    assert!(list.items()[1].1);
    let DrawItem::RectEx {
        center,
        angle,
        scale,
        color,
        ..
    } = rect
    else {
        panic!("expected RectEx")
    };
    assert_eq!(center, pos(4, -2));
    assert_eq!(angle, Angle::QUARTER_TURN);
    assert_eq!(scale, Vec2Fx::new(Fx::from_int(3), Fx(3 << 15)));
    assert_eq!(color, Color::Cyan);
    let DrawItem::SpriteEx {
        sprite,
        frame,
        angle,
        flip_y,
        layer,
        ..
    } = sprite
    else {
        panic!("expected SpriteEx")
    };
    assert_eq!(sprite, BOX);
    assert_eq!(frame, 7);
    assert_eq!(angle.bits(), 1234);
    assert!(flip_y);
    assert_eq!(layer, -3);
}
