//! Where rectangles land, what order they go in, and how they cover each other.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::one_bit::OneBit;
use game::{BlendMode, ClipRect, Color, DrawItem, DrawList, FillShape, Rgba, Space, View};
use render_mono::{Frame, Kind, Renderer, Scene};

const BLACK: Rgba = Rgba::rgb(0, 0, 0);
const GREY: Rgba = Rgba::rgb(128, 128, 128);

fn fx(v: f64) -> Fx {
    Fx::parse(&format!("{v}")).unwrap()
}

fn at(x: f64, y: f64) -> WorldPos {
    WorldPos::from_units(fx(x), fx(y))
}

fn fill(x: f64, y: f64, w: f64, h: f64, color: Rgba, layer: i8) -> DrawItem {
    DrawItem::Fill {
        center: at(x, y),
        half: Vec2Fx::new(fx(w / 2.0), fx(h / 2.0)),
        shape: FillShape::Rect,
        color,
        layer,
    }
}

fn view(x: f64, y: f64, half_height: f64) -> View {
    View {
        center: at(x, y),
        half_height: fx(half_height),
    }
}

fn draw(list: &DrawList, view: View) -> Renderer {
    let mut renderer = Renderer::new([64, 32], OneBit::PATTERN);
    renderer.draw(&Scene {
        list,
        view,
        background: None,
    });
    renderer
}

/// Left, top, right and bottom of the black pixels, the last two just past the end.
fn black_box(frame: &Frame) -> [u16; 4] {
    let mut found = [u16::MAX, u16::MAX, 0, 0];
    for (x, y) in (0..32).flat_map(|y| (0..64).map(move |x| (x, y))) {
        if !frame.white(x, y) {
            let [l, t, r, b] = found;
            found = [l.min(x), t.min(y), r.max(x + 1), b.max(y + 1)];
        }
    }
    found
}

fn blacks(frame: &Frame) -> usize {
    let all = (0..32).flat_map(|y| (0..64).map(move |x| (x, y)));
    all.filter(|(x, y)| !frame.white(*x, *y)).count()
}

#[test]
fn a_unit_is_a_pixel_when_the_view_is_the_screen() {
    let mut world = DrawList::default();
    world.push(1, false, fill(10.0, 5.0, 4.0, 6.0, BLACK, 0));
    let r = draw(&world, view(0.0, 0.0, 16.0));
    // Up is up in the world: y from 2 to 8 is 8 to 14 rows down from the top.
    assert_eq!(black_box(r.frame()), [40, 8, 44, 14]);
    assert_eq!(
        (r.work().items, r.work().spans, r.work().pixels),
        (1, 6, 24)
    );
    let twice = draw(&world, view(8.0, 4.0, 8.0));
    assert_eq!(black_box(twice.frame()), [32, 8, 40, 20]);

    let mut screen = DrawList::default();
    screen.push_in(Space::Screen, 1, false, fill(10.0, 5.0, 4.0, 6.0, BLACK, 0));
    let r = draw(&screen, view(500.0, 0.0, 7.0));
    assert_eq!(black_box(r.frame()), [8, 2, 12, 8]);
}

#[test]
fn every_word_edge_is_cut_exactly() {
    for (x0, w) in [
        (0, 1),
        (31, 1),
        (31, 2),
        (32, 32),
        (5, 59),
        (0, 64),
        (63, 1),
        (30, 34),
    ] {
        let mut list = DrawList::default();
        let (x, w2) = (f64::from(x0) + f64::from(w) / 2.0, f64::from(w));
        list.push_in(Space::Screen, 1, false, fill(x, 1.5, w2, 1.0, BLACK, 0));
        let r = draw(&list, view(0.0, 0.0, 16.0));
        let end = (x0 + w) as u16;
        assert_eq!(black_box(r.frame()), [x0 as u16, 1, end, 2]);
        assert_eq!(blacks(r.frame()), w as usize);
    }
}

#[test]
fn neighbours_share_an_edge_wherever_the_camera_is() {
    for half_height in [16.0, 11.3, 7.77] {
        for step in 0..80 {
            let (cx, cy) = (1020.0 + f64::from(step) * 0.137, f64::from(step) * -0.31);
            // Translucent black over itself would show an overlap, and a gap is white.
            let mut list = DrawList::default();
            for i in -12..12 {
                for j in -12..12 {
                    let (x, y) = (1024.0 + 3.0 * f64::from(i), -8.0 + 3.0 * f64::from(j));
                    list.push(1, false, fill(x, y, 3.0, 3.0, BLACK, 0));
                }
            }
            let r = draw(&list, view(cx, cy, half_height));
            let [l, t, rr, b] = black_box(r.frame());
            let area = usize::from(rr - l) * usize::from(b - t);
            assert_eq!(blacks(r.frame()), area, "a gap at camera {cx}, {cy}");
            assert_eq!(
                r.work().pixels as usize,
                area,
                "an overlap at camera {cx}, {cy}"
            );
        }
    }
}

#[test]
fn a_box_keeps_its_size_and_the_camera_moves_all_by_one_amount() {
    let mut list = DrawList::default();
    list.push(1, false, fill(0.3, 0.2, 5.0, 5.0, BLACK, 0));
    list.push(2, false, fill(9.9, 0.2, 5.0, 5.0, BLACK, 0));
    let mut widths = Vec::new();
    for step in 0..60 {
        let r = draw(&list, view(f64::from(step) * 0.1, 0.0, 16.0));
        let [l, t, right, b] = black_box(r.frame());
        widths.push((right - l, b - t));
        assert_eq!(blacks(r.frame()), 50);
    }
    widths.dedup();
    assert_eq!(widths.len(), 1, "{widths:?}");
}

#[test]
fn far_from_the_origin_is_the_same_as_near() {
    let picture = |x: i32| {
        let mut list = DrawList::default();
        let mut item = fill(0.0, 0.0, 9.0, 9.0, GREY, 0);
        let mut camera = view(2.0, 1.0, 16.0);
        if let DrawItem::Fill { center, .. } = &mut item {
            center.chunk = [x, -x];
        }
        camera.center.chunk = [x, -x];
        list.push(1, false, item);
        draw(&list, camera).frame().clone()
    };
    assert_eq!(picture(0), picture(2_000_000_000));
    // Something in another part of the world entirely is not drawn, and nothing overflows.
    let mut list = DrawList::default();
    let mut item = fill(0.0, 0.0, 9.0, 9.0, BLACK, 0);
    if let DrawItem::Fill { center, .. } = &mut item {
        center.chunk = [i32::MAX, i32::MIN];
    }
    list.push(1, false, item);
    let mut camera = view(0.0, 0.0, 30000.0);
    camera.center.chunk = [i32::MIN, i32::MAX];
    assert_eq!(blacks(draw(&list, camera).frame()), 0);
}

#[test]
fn the_ground_carries_its_pattern_when_the_camera_moves() {
    let mut list = DrawList::default();
    list.push(
        1,
        false,
        fill(0.0, 0.0, 400.0, 400.0, Rgba::rgb(90, 90, 90), 0),
    );
    let still = draw(&list, view(0.0, 0.0, 16.0)).frame().clone();
    for (dx, dy) in [(1, 0), (0, 1), (3, 5), (8, 8), (1021, 3)] {
        let moved = draw(&list, view(f64::from(dx % 100), f64::from(dy), 16.0));
        let dx = dx % 100;
        for (x, y) in (0..24).flat_map(|y| (0..32).map(move |x| (x, y))) {
            // The camera went right and up, so what it shows went left and down.
            let (from, to) = ((x + dx % 8, y), (x, y + dy));
            assert_eq!(still.white(from.0, from.1), moved.frame().white(to.0, to.1));
        }
    }
}

#[test]
fn layers_then_the_list_decide_what_is_on_top_and_the_screen_is_over_the_world() {
    let white = Rgba::rgb(255, 255, 255);
    let mut list = DrawList::default();
    list.push(1, false, fill(0.0, 0.0, 8.0, 8.0, white, 3));
    list.push(2, false, fill(0.0, 0.0, 16.0, 16.0, BLACK, 2));
    list.push(3, false, fill(0.0, 0.0, 30.0, 30.0, BLACK, -7));
    assert_eq!(blacks(draw(&list, view(0.0, 0.0, 16.0)).frame()), 900 - 64);
    list.push_in(
        Space::Screen,
        4,
        false,
        fill(32.0, 16.0, 6.0, 6.0, BLACK, -128),
    );
    assert_eq!(
        blacks(draw(&list, view(0.0, 0.0, 16.0)).frame()),
        900 - 64 + 36
    );
}

#[test]
fn a_clip_cuts_and_ends_with_its_item() {
    let mut list = DrawList::default();
    let clip = ClipRect::new(-5, 4, 15, 3);
    list.push_clipped(1, false, fill(32.0, 16.0, 64.0, 32.0, BLACK, 0), clip);
    assert_eq!(
        black_box(draw(&list, view(0.0, 0.0, 16.0)).frame()),
        [0, 4, 10, 7]
    );
    list.push_in(
        Space::Screen,
        2,
        false,
        fill(60.0, 30.0, 2.0, 2.0, BLACK, 0),
    );
    assert_eq!(blacks(draw(&list, view(0.0, 0.0, 16.0)).frame()), 30 + 4);
}

#[test]
fn alpha_covers_part_and_blends_only_lighten_or_darken() {
    let over = |under: Rgba, top: Rgba, blend: BlendMode| {
        let mut list = DrawList::default();
        list.push_in(
            Space::Screen,
            1,
            false,
            fill(32.0, 16.0, 64.0, 32.0, under, 0),
        );
        let item = fill(32.0, 16.0, 64.0, 32.0, top, 1);
        list.push_blended(Space::Screen, 2, false, item, blend);
        blacks(draw(&list, view(0.0, 0.0, 16.0)).frame()) * 64 / 2048
    };
    let white = Rgba::rgb(255, 255, 255);
    let shade = |a| BLACK.with_alpha(a);
    let alphas = [0, 12, 64, 128, 243, 255].map(|a| over(white, shade(a), BlendMode::Alpha));
    assert_eq!(alphas, [0, 0, 16, 32, 64, 64]);
    // A half-clear shadow on a half grey leaves a quarter white: the two patterns do not line up.
    assert_eq!(over(GREY, shade(128), BlendMode::Alpha), 48);
    assert_eq!(over(BLACK, GREY, BlendMode::Add), 32);
    assert_eq!(over(white, GREY, BlendMode::Screen), 0);
    assert_eq!(over(GREY, BLACK, BlendMode::Add), 32);
    assert_eq!(over(white, GREY, BlendMode::Multiply), 32);
    assert_eq!(over(BLACK, white, BlendMode::Multiply), 64);
}

#[test]
fn what_is_left_out_is_named_and_counted_afresh_each_frame() {
    let light = || DrawItem::Light {
        center: at(0.0, 0.0),
        radius: fx(5.0),
        color: Color::White,
        intensity: 255,
    };
    let mut list = DrawList::default();
    list.push(1, false, light());
    list.push(2, false, light());
    let mut renderer = draw(&list, view(0.0, 0.0, 16.0));
    let found: Vec<_> = renderer.report().found().collect();
    assert_eq!(found, [(Kind::Light, 2)]);
    assert!(Kind::Light.message().contains("light"));
    let empty = DrawList::default();
    renderer.draw(&Scene {
        list: &empty,
        view: view(0.0, 0.0, 16.0),
        background: None,
    });
    assert_eq!(renderer.report().found().count(), 0);
}
