#![allow(clippy::field_reassign_with_default)]

use fixed::{Fx, WorldPos};
use game::{Atlas, AtlasSprite, Color, DrawItem, DrawList, Emitter, EmitterConfig, SpriteId};

static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &[],
    sprites: &[AtlasSprite::new("spark", 0, 3)],
};

const SPARK: SpriteId = SpriteId::new(&ATLAS, 0);

fn at(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn text(value: &str) -> String {
    value.to_string()
}

fn plain() -> EmitterConfig {
    let mut config = EmitterConfig::default();
    config.spawn_rate = text("0");
    config.lifetime = [6, 6];
    config.speed = [text("0"), text("0")];
    config.direction = [text("0"), text("-1")];
    config.spread = text("0");
    config.gravity = [text("0"), text("0")];
    config.drag = text("1");
    config.size = [text("1"), text("2")];
    config.colors = vec![Color::Red, Color::Blue];
    config.cap = 8;
    config
}

fn ids(list: &DrawList) -> Vec<u32> {
    list.items().iter().map(|(id, _, _)| *id).collect()
}

#[test]
fn particles_draw_keep_stable_ids_and_follow_the_ramp() {
    let mut emitter = Emitter::new(plain(), at(0, 0)).unwrap();
    emitter.set_continuous(false);
    emitter.burst(2);
    emitter.tick(5, 0, 1);

    let mut list = DrawList::default();
    emitter.draw(&mut list, 100);
    assert_eq!(ids(&list), [100, 101]);
    let DrawItem::Circle {
        center,
        radius,
        color,
    } = &list.items()[0].2
    else {
        panic!("expected a circle")
    };
    assert_eq!(*center, at(0, 0));
    assert_eq!(*radius, Fx::from_int(1));
    assert_eq!(*color, Color::Red);

    for tick in 1..=3 {
        emitter.tick(5, tick, 1);
    }
    list.clear();
    emitter.draw(&mut list, 100);
    assert_eq!(ids(&list), [100, 101]);
    let DrawItem::Circle { color, .. } = &list.items()[0].2 else {
        panic!("expected a circle")
    };
    assert_eq!(*color, Color::Blue);

    for tick in 4..=5 {
        emitter.tick(5, tick, 1);
    }
    list.clear();
    emitter.draw(&mut list, 100);
    let DrawItem::Circle { radius, .. } = &list.items()[0].2 else {
        panic!("expected a circle")
    };
    assert_eq!(*radius, Fx::from_int(2));

    emitter.tick(5, 6, 1);
    list.clear();
    emitter.draw(&mut list, 100);
    assert!(list.items().is_empty());
}

#[test]
fn a_named_sprite_advances_frames_over_the_lifetime() {
    let mut config = plain();
    config.lifetime = [5, 5];
    config.sprite = Some(SPARK);
    config.sprite_ticks = 1;
    config.size = [text("0.5"), text("0.5")];
    config.colors = vec![Color::Green];
    let mut emitter = Emitter::new(config, at(2, 3)).unwrap();
    emitter.set_continuous(false);
    emitter.burst(1);

    for tick in 0..4 {
        emitter.tick(9, tick, 2);
        let mut list = DrawList::default();
        emitter.draw(&mut list, 7);
        assert_eq!(ids(&list), [7]);
        let DrawItem::Sprite {
            center,
            half,
            sprite,
            frame,
            flip_x,
            tint,
            layer,
        } = &list.items()[0].2
        else {
            panic!("expected a sprite")
        };
        assert_eq!(*center, at(2, 3));
        assert_eq!(
            *half,
            fixed::Vec2Fx::new(Fx::parse("0.5").unwrap(), Fx::parse("0.5").unwrap())
        );
        assert_eq!(*sprite, SPARK);
        assert_eq!(*frame, (tick % 3) as u16);
        assert!(!*flip_x);
        assert_eq!(*tint, Color::Green);
        assert_eq!(*layer, 0);
    }
}
