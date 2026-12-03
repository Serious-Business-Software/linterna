//! Sprite ids name packed images and wrap their frames; draw list entries record their space.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{
    Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, SCREEN_SIZE, Space, SpriteId,
};

static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &[
        AtlasRect::new(0, 1, 1, 8, 8),
        AtlasRect::new(0, 10, 1, 4, 4),
        AtlasRect::new(0, 15, 1, 4, 4),
        AtlasRect::new(0, 20, 1, 4, 4),
    ],
    sprites: &[
        AtlasSprite::new("box", 0, 1),
        AtlasSprite::new("walk", 1, 3),
    ],
};

static OTHER: Atlas = Atlas {
    pages: &[],
    rects: &[AtlasRect::new(0, 1, 1, 8, 8)],
    sprites: &[AtlasSprite::new("box", 0, 1)],
};

const BOX: SpriteId = SpriteId::new(&ATLAS, 0);
const WALK: SpriteId = SpriteId::new(&ATLAS, 1);

fn sprite(id: SpriteId) -> DrawItem {
    DrawItem::Sprite {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half: Vec2Fx::new(Fx::ONE, Fx::ONE),
        sprite: id,
        frame: 0,
        flip_x: false,
        tint: Color::White,
        layer: 0,
    }
}

#[test]
fn a_sprite_id_finds_its_name_and_wraps_its_frames() {
    assert_eq!(WALK.name(), "walk");
    assert_eq!(WALK.frames(), 3);
    assert_eq!(WALK.rect(0), Some(AtlasRect::new(0, 10, 1, 4, 4)));
    assert_eq!(WALK.rect(4), WALK.rect(1));
    assert_eq!(WALK.rect(2).unwrap().x, 20);
    assert_eq!(BOX.rect(7), BOX.rect(0));
    let broken = SpriteId::new(&ATLAS, 9);
    assert_eq!(broken.rect(0), None);
    assert_eq!(broken.frames(), 0);
}

#[test]
fn ids_are_equal_only_for_the_same_atlas_and_index() {
    assert_eq!(BOX, SpriteId::new(&ATLAS, 0));
    assert_ne!(BOX, WALK);
    assert_ne!(BOX, SpriteId::new(&OTHER, 0));
    assert!(std::ptr::eq(BOX.atlas(), &ATLAS));
    assert_ne!(sprite(BOX), sprite(WALK));
}

#[test]
fn lookup_by_name_finds_the_generated_index() {
    assert_eq!(ATLAS.sprite("walk"), Some(WALK));
    assert_eq!(ATLAS.sprite("box"), Some(BOX));
    assert_eq!(ATLAS.sprite("nope"), None);
}

#[test]
fn push_is_world_and_push_in_records_screen() {
    assert_eq!(SCREEN_SIZE, [1280, 720]);
    assert_eq!(Space::default(), Space::World);
    let mut list = DrawList::default();
    list.push(1, false, sprite(BOX));
    list.push_in(Space::Screen, 2, true, sprite(WALK));
    list.push_in(Space::World, 3, false, sprite(BOX));
    assert_eq!(list.items().len(), 3);
    assert_eq!(list.items()[1], (2, true, sprite(WALK)));
    let spaces: Vec<Space> = (0..3).map(|i| list.space(i)).collect();
    assert_eq!(spaces, [Space::World, Space::Screen, Space::World]);
    list.clear();
    assert!(list.items().is_empty());
    list.push(4, false, sprite(BOX));
    assert_eq!(list.space(0), Space::World);
}

#[test]
fn debug_names_the_sprite() {
    let text = format!("{:?}", sprite(WALK));
    assert!(text.contains("\"walk\""), "{text}");
    assert!(!text.contains("pages"), "{text}");
}
