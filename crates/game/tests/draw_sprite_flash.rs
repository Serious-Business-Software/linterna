//! Sprite flashes on a draw list (FX-1): a sprite pushed with `push_flashed` reports its flash by index, plain items
//! and a flash with alpha 0 report none, and flashes take part in cloning, equality, printing and `clear`.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{Color, DrawItem, DrawList, Rgba, Space, SpriteId};

const WHITE: Rgba = Rgba::rgb(255, 255, 255);

fn sprite() -> DrawItem {
    static ATLAS: game::Atlas = game::Atlas {
        pages: &[],
        rects: &[game::AtlasRect::new(0, 0, 0, 8, 8)],
        sprites: &[game::AtlasSprite::new("hero", 0, 1)],
    };
    DrawItem::Sprite {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half: Vec2Fx::new(Fx::ONE, Fx::ONE),
        sprite: SpriteId::new(&ATLAS, 0),
        frame: 0,
        flip_x: false,
        tint: Color::White,
        layer: 0,
    }
}

#[test]
fn a_flashed_sprite_reports_its_flash_and_others_report_none() {
    let mut list = DrawList::default();
    list.push(1, false, sprite());
    list.push_flashed(Space::World, 2, false, sprite(), WHITE);
    list.push_flashed(Space::Screen, 3, true, sprite(), Rgba::new(255, 0, 0, 128));
    list.push_flashed(Space::World, 4, false, sprite(), WHITE.with_alpha(0));
    let flashes: Vec<Option<Rgba>> = (0..5).map(|i| list.flash(i)).collect();
    assert_eq!(
        flashes,
        [
            None,
            Some(WHITE),
            Some(Rgba::new(255, 0, 0, 128)),
            None,
            None
        ]
    );
    assert_eq!(list.space(2), Space::Screen);
    assert_eq!(list.items().len(), 4);
}

#[test]
fn flashes_clone_compare_print_and_clear() {
    let mut list = DrawList::default();
    list.push(1, false, sprite());
    assert!(!format!("{list:?}").contains("flashes"));
    list.push_flashed(Space::World, 2, false, sprite(), WHITE);
    assert!(format!("{list:?}").contains("flashes"));

    let copy = list.clone();
    assert_eq!(copy, list);
    assert_eq!(copy.flash(1), Some(WHITE));
    let mut plain = DrawList::default();
    for (id, snap, item) in list.items() {
        plain.push(*id, *snap, item.clone());
    }
    assert_ne!(plain, list, "flashes take part in equality");

    list.clear();
    list.push(1, false, sprite());
    assert_eq!(list.flash(0), None, "clear forgets the flashes");
}
