//! Which sprite is in front, pictures that change only a little, compressed art, and saves over a damaged one.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, Space, SpriteId, View};
use snes::ppu::{OamSprite, Projector, unpack_oam_entry};
use snes::render::render_rgba;
use snes::sram::Sram;

const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];

/// Two images of 8x8 pixels beside each other, one red and one green, as a PNG that is really compressed.
fn png() -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, 16, 8);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Best);
    encoder.set_adaptive_filter(png::AdaptiveFilterType::Adaptive);
    let color = |i: usize| if i % 16 < 8 { RED } else { GREEN };
    let data: Vec<u8> = (0..128)
        .flat_map(|i| color(i).into_iter().chain([255]))
        .collect();
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&data).unwrap();
    writer.finish().unwrap();
    assert!(out.len() < 200, "{} bytes", out.len());
    out
}

/// The red and the green image.
fn images() -> [SpriteId; 2] {
    let rect = |x| AtlasRect {
        page: 0,
        x,
        y: 0,
        w: 8,
        h: 8,
    };
    let sprite = |first| AtlasSprite {
        first,
        frames: 1,
        name: "image",
    };
    let page: &'static [u8] = png().leak();
    let atlas: &'static Atlas = Box::leak(Box::new(Atlas {
        pages: vec![page].leak(),
        rects: vec![rect(0), rect(8)].leak(),
        sprites: vec![sprite(0), sprite(1)].leak(),
    }));
    [SpriteId::new(atlas, 0), SpriteId::new(atlas, 1)]
}

fn projector() -> Projector {
    Projector::new([256, 224])
}

/// A picture of sprites: the image, the middle, and the layer of each.
fn picture(items: &[(SpriteId, [i32; 2], i8)]) -> DrawList {
    let mut list = DrawList::default();
    for (i, (sprite, [x, y], layer)) in items.iter().enumerate() {
        let item = DrawItem::Sprite {
            center: WorldPos::from_units(Fx::from_int(*x), Fx::from_int(*y)),
            half: Vec2Fx::new(Fx::from_int(4), Fx::from_int(4)),
            sprite: *sprite,
            frame: 0,
            flip_x: false,
            tint: Color::White,
            layer: *layer,
        };
        list.push_in(Space::Screen, i as u32 + 1, false, item);
    }
    list
}

fn shown(projector: &mut Projector, list: &DrawList) -> Vec<u8> {
    let view = View {
        center: WorldPos::default(),
        half_height: Fx::from_int(112),
    };
    render_rgba(projector.project(list, &view, None))
}

fn pixel(rgba: &[u8], x: usize, y: usize) -> [u8; 3] {
    let at = (y * 256 + x) * 4;
    [rgba[at], rgba[at + 1], rgba[at + 2]]
}

#[test]
fn the_sprite_drawn_last_is_in_front_on_the_console_too() {
    let [red, green] = images();
    for (layers, front) in [([1, 1], GREEN), ([1, 2], GREEN), ([2, 1], RED)] {
        let mut projector = projector();
        let items = [(red, [100, 100], layers[0]), (green, [104, 100], layers[1])];
        let rgba = shown(&mut projector, &picture(&items));
        assert_eq!(pixel(&rgba, 97, 100), RED);
        assert_eq!(pixel(&rgba, 102, 100), front, "layers {layers:?}");
        assert_eq!(pixel(&rgba, 107, 100), GREEN);
        // The PPU has the sprite with the lowest number in front.
        let oam = projector.frame().oam_bytes();
        let all = (0..128).map(|i| unpack_oam_entry(oam, i));
        let xs: Vec<i16> = all.filter(|s: &OamSprite| s.y < 224).map(|s| s.x).collect();
        let wanted = if front == GREEN { [100, 96] } else { [96, 100] };
        assert_eq!(xs, wanted);
    }
}

#[test]
fn a_picture_does_not_depend_on_the_ones_before() {
    let [red, green] = images();
    let pictures = [
        vec![(red, [20, 20], 1), (green, [60, 60], 1)],
        vec![(red, [25, 20], 1), (green, [-2, 223], 1)],
        vec![(green, [25, 30], 1), (green, [70, 60], 1)],
        vec![(green, [300, 30], 1), (red, [70, 60], 1)],
        vec![(red, [70, 60], 1)],
        vec![(red, [74, 60], 3), (green, [72, 60], 2), (red, [9, 9], 1)],
        vec![],
        vec![(red, [20, 20], 1), (green, [60, 60], 1)],
    ];
    let mut kept = projector();
    for (i, items) in pictures.iter().enumerate() {
        let list = picture(items);
        let rgba = shown(&mut kept, &list);
        assert!(
            rgba == shown(&mut projector(), &list),
            "picture {i} is not the one that a new projector shows"
        );
    }
}

#[test]
fn a_damaged_save_does_not_stop_the_next_one() {
    let mut sram = Sram::default();
    sram.write_slot("slot0", "the first").unwrap();
    // The power was lost while the save was written.
    let mut bytes = sram.as_bytes().to_vec();
    bytes[20] ^= 0xFF;
    assert!(Sram::from_bytes(bytes.clone()).is_err());
    let mut sram = Sram::default();
    sram.as_mut_bytes().copy_from_slice(&bytes);
    assert!(sram.read_slot("slot0").is_err());
    sram.write_slot("slot0", "the second").unwrap();
    let text = sram.read_slot("slot0").unwrap();
    assert_eq!(text.as_deref(), Some("the second"));
}
