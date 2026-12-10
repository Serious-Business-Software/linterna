//! Materials in a built frame (render contract, Fixed rule 10): each item drawn with a material goes into a batch of
//! its material and item family, batches split where the material changes, the draw order (space, layer, list order)
//! stays as it is without materials, and each instance carries its four parameters.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::render::{MaterialId, MaterialUse, TargetId};
use game::{
    Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, FillShape, Rgba, Space, SpriteId,
    View,
};
use render::draw_list::camera_for_view;
use render::frame::{Family, Frame, Pipe, build_frame};

static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &[AtlasRect::new(0, 1, 1, 8, 6), AtlasRect::new(1, 2, 2, 4, 4)],
    sprites: &[AtlasSprite::new("box", 0, 1), AtlasSprite::new("far", 1, 1)],
};

const BOX: SpriteId = SpriteId::new(&ATLAS, 0);
const FAR: SpriteId = SpriteId::new(&ATLAS, 1);
const FLASH: MaterialId = MaterialId::new("flash");
const WAVE: MaterialId = MaterialId::new("wave");

fn pos(x: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::ZERO)
}

fn sprite(x: i32, layer: i8, id: SpriteId) -> DrawItem {
    DrawItem::Sprite {
        center: pos(x),
        half: Vec2Fx::new(Fx::ONE, Fx::ONE),
        sprite: id,
        frame: 0,
        flip_x: false,
        tint: Color::White,
        layer,
    }
}

fn use_of(material: MaterialId, n: i32) -> MaterialUse {
    let p = [n, n + 1, -n, 0].map(|v| Fx::ratio(v, 4));
    MaterialUse::new(material, p)
}

fn params(n: i32) -> [f32; 4] {
    [n, n + 1, -n, 0].map(|v| v as f32 / 4.0)
}

fn build(list: &DrawList) -> Frame {
    let view = View {
        center: pos(0),
        half_height: Fx::from_int(9),
    };
    let camera = camera_for_view(&view, 16.0 / 9.0);
    let mut frame = Frame::default();
    build_frame(list, list, 1.0, &camera, &mut frame);
    frame
}

fn material(family: Family, source: u16, material: MaterialId) -> Pipe {
    Pipe::Material {
        family,
        source,
        material,
    }
}

fn batches(frame: &Frame) -> Vec<(Space, Pipe, std::ops::Range<u32>)> {
    let each = frame.batches.iter();
    each.map(|b| (b.space, b.pipe, b.range.clone())).collect()
}

#[test]
fn batches_split_where_the_material_changes_and_keep_the_draw_order() {
    let mut list = DrawList::default();
    list.push(1, false, sprite(-4, 0, BOX));
    list.push_material(Space::World, 2, false, sprite(-3, 0, BOX), use_of(FLASH, 1));
    list.push_material(Space::World, 3, false, sprite(-2, 0, BOX), use_of(FLASH, 2));
    list.push_material(Space::World, 4, false, sprite(-1, 0, BOX), use_of(WAVE, 3));
    list.push(5, false, sprite(0, 0, BOX));
    // Layer -1 draws first, so these come before everything above.
    list.push_material(Space::World, 6, false, sprite(1, -1, BOX), use_of(FLASH, 4));
    list.push_material(Space::World, 7, false, sprite(2, -1, FAR), use_of(FLASH, 5));
    list.push_material(Space::Screen, 8, false, sprite(3, 0, BOX), use_of(FLASH, 6));
    let frame = build(&list);
    let atlas = |m| material(Family::Atlas, 0, m);
    assert_eq!(
        batches(&frame),
        [
            (Space::World, atlas(FLASH), 0..1),
            // Another page is another source texture, so another batch.
            (Space::World, material(Family::Atlas, 1, FLASH), 1..2),
            (Space::World, Pipe::Atlas, 2..3),
            (Space::World, atlas(FLASH), 3..5),
            (Space::World, atlas(WAVE), 5..6),
            (Space::World, Pipe::Atlas, 6..7),
            (Space::Screen, atlas(FLASH), 7..8),
        ]
    );
    let xs: Vec<f32> = frame.sprites.iter().map(|s| s.pos[0]).collect();
    assert_eq!(xs, [1.0, 2.0, -4.0, -3.0, -2.0, -1.0, 0.0, 3.0 - 640.0]);
    let zero = [0.0; 4];
    assert_eq!(
        frame.sprite_params,
        [
            params(4),
            params(5),
            zero,
            params(1),
            params(2),
            params(3),
            zero,
            params(6)
        ]
    );
    assert!(frame.target_params.is_empty());
}

#[test]
fn each_family_gets_its_own_pipe_and_other_items_stay_plain() {
    let mut list = DrawList::default();
    let ex = DrawItem::SpriteEx {
        center: pos(-3),
        half: Vec2Fx::new(Fx::ONE, Fx::ONE),
        angle: Angle::ZERO,
        scale: Vec2Fx::new(Fx::ONE, Fx::ONE),
        sprite: FAR,
        frame: 0,
        flip_x: false,
        flip_y: false,
        tint: Color::White,
        layer: 0,
    };
    let target = DrawItem::Target {
        center: pos(-1),
        half: Vec2Fx::new(Fx::ONE, Fx::ONE),
        target: TargetId(3),
        source: None,
        angle: Angle::ZERO,
        flip_x: false,
        flip_y: false,
        tint: Rgba::rgb(255, 255, 255),
        layer: 0,
    };
    let fill = DrawItem::Fill {
        center: pos(1),
        half: Vec2Fx::new(Fx::ONE, Fx::ONE),
        shape: FillShape::Ellipse,
        color: Rgba::rgb(10, 20, 30),
        layer: 0,
    };
    let rect = DrawItem::Rect {
        center: pos(3),
        half: Vec2Fx::new(Fx::ONE, Fx::ONE),
        color: Color::Green,
    };
    list.push_material(Space::World, 1, false, ex, use_of(FLASH, 1));
    list.push_material(Space::World, 2, false, target, use_of(FLASH, 2));
    list.push_material(Space::World, 3, false, fill, use_of(FLASH, 3));
    list.push_material(Space::World, 4, false, rect, use_of(FLASH, 4));
    list.push(5, false, sprite(4, 0, BOX));
    let frame = build(&list);
    assert_eq!(
        batches(&frame),
        [
            (
                Space::World,
                material(Family::TransformedAtlas, 1, FLASH),
                0..1
            ),
            (Space::World, material(Family::Target, 3, FLASH), 0..1),
            (Space::World, material(Family::Fill, 0, FLASH), 1..2),
            (Space::World, Pipe::Shapes, 0..1),
            (Space::World, Pipe::Atlas, 2..3),
        ]
    );
    assert_eq!(frame.sprite_params, [params(1), params(3)]);
    assert_eq!(frame.target_params, [params(2)]);
    assert_eq!(Family::Target.plain(3), Pipe::Target(TargetId(3)));
    assert_eq!(Family::Fill.plain(0), Pipe::Atlas);
    assert_eq!(Family::TransformedAtlas.plain(1), Pipe::TransformedAtlas);
    assert_eq!(Family::Atlas.plain(1), Pipe::Atlas);
}

#[test]
fn clearing_the_frame_clears_the_parameters() {
    let mut list = DrawList::default();
    list.push_material(Space::World, 1, false, sprite(0, 0, BOX), use_of(WAVE, 1));
    let mut frame = build(&list);
    assert_eq!(frame.sprite_params.len(), 1);
    frame.clear();
    assert!(frame.sprite_params.is_empty() && frame.target_params.is_empty());
}
