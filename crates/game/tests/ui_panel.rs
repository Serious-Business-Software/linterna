//! A UI panel draws its nine-slice frames in screen space without changing button drawing.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::nineslice::NineSlice;
use game::{
    Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, SCREEN_SIZE, Space, SpriteId, Ui,
    UiRect,
};

static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &[AtlasRect::new(0, 0, 0, 12, 12)],
    sprites: &[AtlasSprite::new("panel", 0, 1)],
};

const PANEL: SpriteId = SpriteId::new(&ATLAS, 0);

fn rect() -> UiRect {
    UiRect::new(
        Fx::from_int(100),
        Fx::from_int(80),
        Fx::from_int(200),
        Fx::from_int(100),
    )
}

#[test]
fn a_panel_draws_nine_screen_pieces_inside_its_rectangle() {
    let ui = Ui::default();
    let mut list = DrawList::default();
    let slice = NineSlice::new([12, 12], [4, 4], [4, 4]);
    ui.draw(&mut list, 10)
        .panel(rect(), slice, PANEL, 0, Color::White);
    assert_eq!(list.items().len(), 9);
    assert_eq!(SCREEN_SIZE, [1280, 720]);
    for (index, (_, _, item)) in list.items().iter().enumerate() {
        assert_eq!(list.space(index), Space::Screen);
        let DrawItem::SpriteRect {
            center,
            half,
            sprite,
            source,
            tint,
            layer,
            ..
        } = item
        else {
            panic!("panel piece is a sprite rectangle: {item:?}");
        };
        assert_eq!(*sprite, PANEL);
        assert_eq!(*tint, Color::White);
        assert_eq!(*layer, 0);
        assert!(u32::from(source.w) > 0 && u32::from(source.h) > 0);
        let at = WorldPos::from_units(Fx::from_int(0), Fx::from_int(0)).delta_to(*center);
        assert!(at.x >= Fx::from_int(100) && at.x <= Fx::from_int(300));
        assert!(at.y >= Fx::from_int(80) && at.y <= Fx::from_int(180));
        assert!(half.x > Fx::ZERO && half.y > Fx::ZERO);
    }
    let first = &list.items()[0].2;
    let DrawItem::SpriteRect { center, half, .. } = first else {
        panic!("not a sprite rectangle");
    };
    let at = WorldPos::from_units(Fx::ZERO, Fx::ZERO).delta_to(*center);
    let expect = Vec2Fx::new(Fx::from_int(102), Fx::from_int(82));
    assert_eq!(at, expect);
    assert_eq!(*half, Vec2Fx::new(Fx::from_int(2), Fx::from_int(2)));
}

#[test]
fn a_button_still_draws_one_rect_and_one_label() {
    let ui = Ui::default();
    let mut list = DrawList::default();
    ui.draw(&mut list, 10).button(3, rect(), "Play");
    assert_eq!(list.items().len(), 2);
    assert!(matches!(list.items()[0].2, DrawItem::Rect { .. }));
    assert!(matches!(list.items()[1].2, DrawItem::Text { .. }));
}
