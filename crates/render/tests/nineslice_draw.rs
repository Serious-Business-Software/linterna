//! A nine-slice panel offscreen: corners stay square and take their source colour while the
//! edges and centre stretch over the panel.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::draw::SourceRect;
use game::nineslice::NineSlice;
use game::{Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, Space, SpriteId, View};
use render::capture::Capturer;
use render::readback::RgbaImage;

/// One 12x12 page frame whose nine 4x4 blocks each have their own colour.
static ATLAS: Atlas = Atlas {
    pages: &[include_bytes!("data/nineslice-atlas.png")],
    rects: &[AtlasRect::new(0, 0, 0, 12, 12)],
    sprites: &[AtlasSprite::new("panel", 0, 1)],
};

const PANEL: SpriteId = SpriteId::new(&ATLAS, 0);

const SIZE: [u32; 2] = [1280, 720];

fn color(hex: u32) -> [u8; 4] {
    [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255]
}

fn near(a: [u8; 4], b: [u8; 4], tol: u8) -> bool {
    (0..3).all(|i| a[i].abs_diff(b[i]) <= tol)
}

fn capture(list: &DrawList) -> RgbaImage {
    let view = View {
        center: WorldPos::default(),
        half_height: Fx::ONE,
    };
    Capturer::new()
        .expect("gpu")
        .capture(list, &view, SIZE)
        .unwrap()
}

#[test]
fn corners_keep_their_colour_and_the_centre_stretches() {
    let slice = NineSlice::new([12, 12], [4, 4], [4, 4]);
    // A 200x100 panel with its top-left at (100, 100).
    let top_left = Vec2Fx::new(Fx::from_int(100), Fx::from_int(100));
    let size = Vec2Fx::new(Fx::from_int(200), Fx::from_int(100));
    let items = slice.items(top_left, size, PANEL, 0, Color::White, 0);
    assert_eq!(items.len(), 9);
    let mut list = DrawList::default();
    for (id, item) in items.into_iter().enumerate() {
        list.push_in(Space::Screen, id as u32, true, item);
    }
    let image = capture(&list);

    let red = color(0xdc2828);
    let green = color(0x28c828);
    let blue = color(0x2828dc);
    let yellow = color(0xdcdc28);
    let cyan = color(0x28dcdc);
    let purple = color(0xdc28dc);
    let orange = color(0xf08c28);
    let white = color(0xf0f0f0);
    let pink = color(0xf078b4);

    for (at, want, name) in [
        ((102, 102), red, "top-left"),
        ((198, 102), green, "top-middle"),
        ((298, 102), blue, "top-right"),
        ((102, 150), yellow, "middle-left"),
        ((200, 150), cyan, "centre"),
        ((298, 150), purple, "middle-right"),
        ((102, 198), orange, "bottom-left"),
        ((200, 198), white, "bottom-middle"),
        ((298, 198), pink, "bottom-right"),
    ] {
        let got = image.pixel(at.0, at.1);
        assert!(near(got, want, 3), "{name}: {got:?} vs {want:?}");
    }
    // Outside the panel stays background.
    let outside = image.pixel(90, 150);
    assert!(!near(outside, white, 40), "outside: {outside:?}");
}

#[test]
fn a_source_rectangle_offsets_the_sampled_texels() {
    // Sampling only the green top-middle block stretches it over the whole quad.
    let item = DrawItem::SpriteRect {
        center: WorldPos {
            chunk: [0, 0],
            local: [Fx::from_int(640), Fx::from_int(360)],
        },
        half: Vec2Fx::new(Fx::from_int(40), Fx::from_int(20)),
        sprite: PANEL,
        frame: 0,
        source: SourceRect::new(4, 0, 4, 4),
        flip_x: false,
        tint: Color::White,
        layer: 0,
    };
    let mut list = DrawList::default();
    list.push_in(Space::Screen, 1, true, item);
    let image = capture(&list);
    let got = image.pixel(640, 360);
    assert!(near(got, color(0x28c828), 3), "{got:?}");
}
