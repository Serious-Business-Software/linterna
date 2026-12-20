//! Text items in a frame: one atlas instance per placed glyph, sampling the glyph page, placed from the text box
//! anchor, on whole pixels in screen space, layered and culled like sprites.

use fixed::{Fx, WorldPos};
use game::text::{Align, FontId};
use game::{Color, DrawItem, DrawList, SCREEN_SIZE, Space, View};
use render::draw_list::camera_for_view;
use render::frame::{AtlasInstance, Batch, Frame, GLYPH_PAGE_BIT, Pipe, build_frame};

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn text(at: WorldPos, s: &str, align: Align, color: Color) -> DrawItem {
    DrawItem::Text {
        pos: at,
        text: s.to_string(),
        font: FontId::DEFAULT,
        px: 24,
        color,
        align,
        max_width: None,
        layer: 0,
    }
}

fn build(prev: &DrawList, curr: &DrawList, t: f32) -> Frame {
    let view = View {
        center: pos(0, 0),
        half_height: Fx::from_int(400),
    };
    let camera = camera_for_view(&view, 16.0 / 9.0);
    let mut frame = Frame::default();
    build_frame(prev, curr, t, &camera, &mut frame);
    frame
}

fn one(space: Space, item: DrawItem) -> DrawList {
    let mut list = DrawList::default();
    list.push_in(space, 1, false, item);
    list
}

/// A glyph instance's left and top edges in virtual screen pixels (y down).
fn screen_corner(g: &AtlasInstance) -> [f32; 2] {
    let [w, h] = SCREEN_SIZE.map(|n| n as f32 / 2.0);
    [w + g.pos[0] - g.half[0], h - (g.pos[1] + g.half[1])]
}

#[test]
fn every_placed_glyph_becomes_a_glyph_page_instance() {
    let list = one(
        Space::Screen,
        text(pos(100, 50), "Hi there", Align::Left, Color::Yellow),
    );
    let frame = build(&list, &list, 1.0);
    let laid = FontId::DEFAULT
        .layout(24, "Hi there", None, Align::Left)
        .unwrap();
    assert_eq!(frame.sprites.len(), laid.glyphs.len());
    assert_eq!(
        frame.batches,
        vec![Batch {
            space: Space::Screen,
            pipe: Pipe::Atlas,
            range: 0..laid.glyphs.len() as u32,
        }]
    );
    assert_eq!(frame.font, Some(FontId::DEFAULT));
    for (g, p) in frame.sprites.iter().zip(&laid.glyphs) {
        assert_ne!(g.packed & GLYPH_PAGE_BIT, 0);
        assert_eq!(
            (g.packed >> 8) & 0xff,
            u32::from(Color::Yellow.palette_index().unwrap())
        );
        let pair = |a: u32, b: u32| a | b << 16;
        assert_eq!(
            g.rect,
            [pair(p.atlas[0], p.atlas[1]), pair(p.width, p.height)]
        );
        assert_eq!(g.half, [p.width as f32 / 2.0, p.height as f32 / 2.0]);
    }
    let first = &laid.glyphs[0];
    let want = [
        100.0 + first.x.0 as f32 / 65536.0,
        50.0 + first.y.0 as f32 / 65536.0,
    ];
    assert_eq!(screen_corner(&frame.sprites[0]), want.map(f32::round));
}

#[test]
fn screen_glyphs_land_on_whole_pixels_even_between_ticks() {
    let prev = one(
        Space::Screen,
        text(pos(101, 50), "a.b,c", Align::Center, Color::White),
    );
    let curr = one(
        Space::Screen,
        text(pos(104, 57), "a.b,c", Align::Center, Color::White),
    );
    let frame = build(&prev, &curr, 0.5);
    assert!(!frame.sprites.is_empty());
    for g in &frame.sprites {
        let [x, y] = screen_corner(g);
        assert_eq!([x, y], [x.round(), y.round()], "{g:?}");
    }
}

#[test]
fn the_anchor_is_the_left_edge_centre_or_right_edge_of_the_box() {
    let laid = FontId::DEFAULT
        .layout(24, "Score", None, Align::Left)
        .unwrap();
    let w = laid.width.0 as f32 / 65536.0;
    let left_of = |align| {
        let frame = build(
            &DrawList::default(),
            &one(
                Space::Screen,
                text(pos(640, 100), "Score", align, Color::White),
            ),
            1.0,
        );
        screen_corner(&frame.sprites[0])[0]
    };
    let left = left_of(Align::Left);
    assert!((left_of(Align::Center) - (left - w / 2.0)).abs() <= 1.0);
    assert!((left_of(Align::Right) - (left - w)).abs() <= 1.0);
}

#[test]
fn world_text_hangs_down_from_its_position_one_unit_per_pixel() {
    let list = one(
        Space::World,
        text(pos(10, 20), "T", Align::Left, Color::White),
    );
    let frame = build(&list, &list, 1.0);
    let laid = FontId::DEFAULT.layout(24, "T", None, Align::Left).unwrap();
    let (g, p) = (&frame.sprites[0], &laid.glyphs[0]);
    let fx = |v: Fx| v.0 as f32 / 65536.0;
    assert_eq!(frame.batches[0].space, Space::World);
    assert_eq!(g.pos[0] - g.half[0], 10.0 + fx(p.x));
    assert_eq!(g.pos[1] + g.half[1], 20.0 - fx(p.y));
}

#[test]
fn clear_missing_sizes_and_offscreen_text_draw_nothing() {
    let clear = one(
        Space::Screen,
        text(pos(100, 50), "Hi", Align::Left, Color::Clear),
    );
    assert!(build(&clear, &clear, 1.0).sprites.is_empty());
    // A size the font was not packed at draws scaled (`text_any_size`); only 0 px draws nothing.
    let mut odd = text(pos(100, 50), "Hi", Align::Left, Color::White);
    if let DrawItem::Text { px, .. } = &mut odd {
        *px = 0;
    }
    let odd = one(Space::Screen, odd);
    assert!(build(&odd, &odd, 1.0).sprites.is_empty());
    let far = one(
        Space::Screen,
        text(pos(5000, 50), "Hi", Align::Left, Color::White),
    );
    assert!(build(&far, &far, 1.0).sprites.is_empty());
}

#[test]
fn text_layers_with_sprites_and_shapes() {
    let mut list = DrawList::default();
    let mut top = text(pos(0, 0), "A", Align::Left, Color::White);
    if let DrawItem::Text { layer, .. } = &mut top {
        *layer = 1;
    }
    list.push(1, false, top);
    list.push(
        2,
        false,
        DrawItem::Rect {
            center: pos(0, 0),
            half: fixed::Vec2Fx::new(Fx::ONE, Fx::ONE),
            color: Color::Green,
        },
    );
    let frame = build(&list, &list, 1.0);
    let pipes: Vec<Pipe> = frame.batches.iter().map(|b| b.pipe).collect();
    assert_eq!(pipes, vec![Pipe::Shapes, Pipe::Atlas]);
}
