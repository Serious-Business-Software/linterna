//! The canvas renderer (platform ports contract, PP-3) beside the GPU's: atlas sprites, plain and turned, with flips,
//! tints and flashes, textured meshes, and text.

mod support;

use fixed::{Angle, Fx, Vec2Fx};
use game::text::{Align, FontId};
use game::{Color, DrawItem, Rgba, SourceRect, Space, SpriteId, TextEffect};
use support::{BOX, SPLIT, at, list, plain, v};

const TEAL: Rgba = Rgba::new(20, 180, 160, 140);

fn sprite(x: i32, y: i32, id: SpriteId, flip_x: bool, tint: Color) -> DrawItem {
    DrawItem::Sprite {
        center: at(x, y),
        half: v(24, 24),
        sprite: id,
        frame: 0,
        flip_x,
        tint,
        layer: 0,
    }
}

#[test]
fn sprites_flips_tints_and_flashes() {
    let turned = |x: i32, flip_y: bool, tint| DrawItem::SpriteEx {
        center: at(x, -40),
        half: v(20, 20),
        angle: Angle::from_degrees(20),
        scale: Vec2Fx::new(Fx::ONE, Fx::ratio(3, 2)),
        sprite: SPLIT,
        frame: 0,
        flip_x: true,
        flip_y,
        tint,
        layer: 0,
    };
    let mut l = list(
        Space::World,
        vec![
            sprite(-120, 40, BOX, false, Color::White),
            sprite(-60, 40, SPLIT, false, Color::White),
            sprite(0, 40, SPLIT, true, Color::Green),
            sprite(60, 40, SPLIT, false, Color::Rgba(TEAL)),
            DrawItem::SpriteRect {
                center: at(-120, -40),
                half: v(24, 12),
                sprite: SPLIT,
                frame: 0,
                source: SourceRect::new(2, 0, 4, 8),
                flip_x: false,
                tint: Color::White,
                layer: 0,
            },
            turned(-50, false, Color::White),
            turned(20, true, Color::Rgba(TEAL)),
        ],
    );
    let flash = Rgba::new(255, 240, 40, 128);
    l.push_flashed(
        Space::World,
        50,
        false,
        sprite(120, 40, SPLIT, false, Color::White),
        flash,
    );
    l.push_flashed(
        Space::World,
        51,
        false,
        turned(100, false, Color::Red),
        flash,
    );
    let d = plain(&l);
    assert!(d.within_4 >= 0.999, "{d:?}");
}

#[test]
fn textured_meshes() {
    let mesh = DrawItem::Mesh {
        origin: at(10, 0),
        sprite: SPLIT,
        frame: 0,
        points: vec![v(-60, -60), v(90, -30), v(0, 75)],
        uvs: vec![[0, 65535], [65535, 65535], [30000, 0]],
        indices: vec![0, 1, 2],
        tint: Rgba::new(255, 200, 255, 220),
        layer: 2,
    };
    let d = plain(&list(Space::World, vec![mesh]));
    assert!(d.within_4 >= 0.998, "{d:?}");
}

#[test]
fn text_in_the_world_and_on_the_screen() {
    let text = |pos, px, effect: Option<TextEffect>| {
        let (text, font) = ("Wave 12: gåté".to_string(), FontId::DEFAULT);
        let (color, align, max_width, layer) = (Color::White, Align::Center, None, 0);
        match effect {
            None => DrawItem::Text {
                pos,
                text,
                font,
                px,
                color,
                align,
                max_width,
                layer,
            },
            Some(effect) => DrawItem::StyledText {
                pos,
                text,
                font,
                px,
                color,
                align,
                max_width,
                layer,
                effect,
            },
        }
    };
    let shadow = TextEffect::Shadow {
        color: Color::Black,
        offset: [2, 2],
    };
    let rim = TextEffect::Outline {
        color: Color::Red,
        width: 1,
    };
    let mut l = list(
        Space::World,
        vec![text(at(0, 60), 24, None), text(at(0, 20), 30, Some(rim))],
    );
    l.push_in(
        Space::Screen,
        10,
        false,
        text(at(640, 460), 48, Some(shadow)),
    );
    l.push_in(Space::Screen, 11, true, text(at(640, 600), 32, None));
    let d = plain(&l);
    assert!(d.within_4 >= 0.995, "{d:?}");
}
