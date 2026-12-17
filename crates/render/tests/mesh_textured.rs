//! Skeletal animation contract test 18 and the layering half of test 17 (rule 20): a textured mesh samples its
//! sprite frame's atlas rectangle on the frame's own page, so a two-triangle mesh on whole pixels captures like the
//! same frame drawn as a `Sprite`; meshes sort with sprites and fills by layer then list order; malformed meshes,
//! clear tints and frames of another atlas draw nothing.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{
    Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, FillShape, Rgba, Space, SpriteId,
    View,
};
use render::capture::Capturer;
use render::draw_list::camera_for_view;
use render::frame::{Frame, Pipe, build_frame};
use render::readback::RgbaImage;

static ATLAS: Atlas = Atlas {
    pages: &[
        include_bytes!("data/sprite-atlas.png"),
        include_bytes!("data/transform-atlas.png"),
    ],
    rects: &[AtlasRect::new(0, 1, 1, 6, 6), AtlasRect::new(1, 0, 0, 8, 8)],
    sprites: &[
        AtlasSprite::new("box", 0, 1),
        AtlasSprite::new("split", 1, 1),
    ],
};

static OTHER: Atlas = Atlas {
    pages: &[include_bytes!("data/sprite-atlas.png")],
    rects: &[AtlasRect::new(0, 1, 1, 6, 6)],
    sprites: &[AtlasSprite::new("box", 0, 1)],
};

const BOX: SpriteId = SpriteId::new(&ATLAS, 0);
const SPLIT: SpriteId = SpriteId::new(&ATLAS, 1);
const WHITE: Rgba = Rgba::rgb(255, 255, 255);

fn at(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

/// A quad of half size `h` at `center`, with the uvs a `Sprite` uses: v runs down the image.
fn mesh(center: WorldPos, h: i32, sprite: SpriteId, tint: Rgba, layer: i8) -> DrawItem {
    DrawItem::Mesh {
        origin: center,
        sprite,
        frame: 0,
        points: vec![v(-h, -h), v(h, -h), v(h, h), v(-h, h)],
        uvs: vec![[0, 65535], [65535, 65535], [65535, 0], [0, 0]],
        indices: vec![0, 1, 2, 0, 2, 3],
        tint,
        layer,
    }
}

fn sprite(center: WorldPos, h: i32, sprite: SpriteId, layer: i8) -> DrawItem {
    DrawItem::Sprite {
        center,
        half: v(h, h),
        sprite,
        frame: 0,
        flip_x: false,
        tint: Color::White,
        layer,
    }
}

fn frame(items: Vec<(Space, DrawItem)>) -> Frame {
    let mut list = DrawList::default();
    for (i, (space, item)) in items.into_iter().enumerate() {
        list.push_in(space, i as u32 + 1, false, item);
    }
    let view = View {
        center: at(0, 0),
        half_height: Fx::from_int(100),
    };
    let mut out = Frame::default();
    build_frame(
        &list,
        &list,
        1.0,
        &camera_for_view(&view, 16.0 / 9.0),
        &mut out,
    );
    out
}

fn capture(item: DrawItem) -> RgbaImage {
    let mut list = DrawList::default();
    list.push(1, false, item);
    let view = View {
        center: at(0, 0),
        half_height: Fx::from_int(32),
    };
    let mut capturer = Capturer::new().expect("gpu");
    capturer.capture(&list, &view, [64, 64]).expect("capture")
}

#[test]
fn a_mesh_captures_like_the_same_frame_as_a_sprite() {
    for (sprite_id, h) in [(BOX, 12), (SPLIT, 16)] {
        let drawn = capture(mesh(at(-4, 2), h, sprite_id, WHITE, 0));
        let expect = capture(sprite(at(-4, 2), h, sprite_id, 0));
        assert_eq!(drawn.width, expect.width);
        let worst = drawn
            .pixels
            .iter()
            .zip(&expect.pixels)
            .map(|(a, b)| a.abs_diff(*b))
            .max();
        assert!(worst <= Some(1), "{sprite_id:?}: off by {worst:?}");
        let background = capture(mesh(at(-4, 2), h, sprite_id, Rgba::new(0, 0, 0, 0), 0));
        assert_ne!(
            drawn.pixels, background.pixels,
            "{sprite_id:?} drew something"
        );
    }
}

#[test]
fn meshes_sort_with_sprites_and_fills_by_layer() {
    let fill = DrawItem::Fill {
        center: at(0, 0),
        half: v(2, 2),
        shape: FillShape::Rect,
        color: WHITE,
        layer: 2,
    };
    let out = frame(vec![
        (Space::World, fill),
        (Space::World, sprite(at(0, 0), 2, BOX, 1)),
        (Space::World, mesh(at(0, 0), 2, SPLIT, WHITE, 1)),
        (Space::World, mesh(at(0, 0), 2, BOX, WHITE, 0)),
    ]);
    let pipes: Vec<(Pipe, u32)> = out
        .batches
        .iter()
        .map(|b| (b.pipe, b.range.len() as u32))
        .collect();
    assert_eq!(
        pipes,
        vec![
            (Pipe::TexturedMesh, 6),
            (Pipe::Atlas, 1),
            (Pipe::TexturedMesh, 6),
            (Pipe::Atlas, 1)
        ]
    );
    assert_eq!(
        out.batches[2].range,
        6..12,
        "the second mesh's vertices follow the first's"
    );
    let pages: Vec<u32> = out.textured.iter().map(|t| t.page).collect();
    assert_eq!(pages, [[0; 6], [1; 6]].concat());
    assert_eq!(
        out.textured[2].uv,
        [7.0, 1.0],
        "the top right of the box's rectangle"
    );
}

#[test]
fn malformed_meshes_draw_nothing() {
    let mut short_uvs = mesh(at(0, 0), 2, BOX, WHITE, 0);
    if let DrawItem::Mesh { uvs, .. } = &mut short_uvs {
        uvs.pop();
    }
    let mut far_index = mesh(at(0, 0), 2, BOX, WHITE, 0);
    if let DrawItem::Mesh { indices, .. } = &mut far_index {
        indices[4] = 4;
    }
    let mut short_triangle = mesh(at(0, 0), 2, BOX, WHITE, 0);
    if let DrawItem::Mesh { indices, .. } = &mut short_triangle {
        indices.push(1);
    }
    let other = mesh(at(0, 0), 2, SpriteId::new(&OTHER, 0), WHITE, 0);
    let clear = mesh(at(0, 0), 2, BOX, Rgba::new(255, 255, 255, 0), 0);
    for item in [short_uvs, far_index, clear] {
        assert!(frame(vec![(Space::World, item)]).textured.is_empty());
    }
    let out = frame(vec![(Space::World, short_triangle), (Space::World, other)]);
    assert_eq!(
        out.textured.len(),
        6,
        "whole triangles only, and not another atlas's frame"
    );
    let screen = frame(vec![(Space::Screen, mesh(at(10, 10), 2, BOX, WHITE, 0))]);
    let flipped = frame(vec![(Space::World, mesh(at(10, 10), 2, BOX, WHITE, 0))]);
    assert_eq!(screen.batches[0].space, Space::Screen);
    assert_ne!(
        screen.textured[2].pos, flipped.textured[2].pos,
        "screen y points down"
    );
}
