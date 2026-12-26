//! Ellipses, digits, turned boxes, polygons and strokes.

mod golden;

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::one_bit::OneBit;
use game::{Color, DrawItem, DrawList, FillShape, Rgba, Space, StrokeRing, View};
use render_mono::{Frame, Kind, Renderer, Scene};

const BLACK: Rgba = Rgba::rgb(0, 0, 0);

fn at(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn grey(l: u8) -> Rgba {
    Rgba::rgb(l, l, l)
}

fn renderer(space: Space, size: [u16; 2], items: Vec<DrawItem>) -> Renderer {
    let mut list = DrawList::default();
    for (id, item) in (0..).zip(items) {
        list.push_in(space, id, false, item);
    }
    let mut renderer = Renderer::new(size, OneBit::PATTERN);
    renderer.draw(&Scene {
        list: &list,
        view: View {
            center: at(0, 0),
            half_height: Fx::from_int(i32::from(size[1]) / 2),
        },
        background: None,
    });
    renderer
}

/// The picture as text, `#` for black.
fn text(frame: &Frame) -> Vec<String> {
    let [w, h] = frame.size();
    let row = |y| {
        (0..w)
            .map(|x| if frame.white(x, y) { '.' } else { '#' })
            .collect()
    };
    (0..h).map(row).collect()
}

fn ellipse(center: WorldPos, half: Vec2Fx, color: Rgba) -> DrawItem {
    DrawItem::Fill {
        center,
        half,
        shape: FillShape::Ellipse,
        color,
        layer: 0,
    }
}

fn line(origin: WorldPos, points: Vec<Vec2Fx>, closed: bool, width: Fx, color: Rgba) -> DrawItem {
    DrawItem::Polyline {
        origin,
        rings: vec![StrokeRing { points, closed }],
        width,
        color,
        layer: 0,
    }
}

#[test]
fn a_small_disc_is_round_and_a_digit_is_the_engines() {
    let disc = DrawItem::Circle {
        center: at(4, 4),
        radius: Fx::from_int(3),
        color: Color::Black,
    };
    let two = DrawItem::Number {
        pos: at(12, 4),
        value: 2,
        digit_height: Fx::from_int(5),
        color: Color::Black,
    };
    let r = renderer(Space::Screen, [16, 8], vec![disc, two]);
    let want = [
        "................",
        "..####..........",
        ".######....###..",
        ".######......#..",
        ".######....###..",
        ".######....#....",
        "..####.....###..",
        "................",
    ];
    assert_eq!(text(r.frame()), want);
    assert_eq!(r.report().found().count(), 0);
}

#[test]
fn numbers_run_left_to_right_around_their_place() {
    let number = |x, value| DrawItem::Number {
        pos: at(x, 4),
        value,
        digit_height: Fx::from_int(5),
        color: Color::Black,
    };
    let r = renderer(Space::Screen, [16, 8], vec![number(8, 107)]);
    let rows = text(r.frame());
    assert_eq!(rows[2], "....#..###.###..");
    assert_eq!(rows[6], "...###.###...#..");
    let ten = renderer(Space::Screen, [64, 8], vec![number(32, u32::MAX)]);
    assert_eq!(ten.work().items, 1);
}

#[test]
fn triangles_that_share_an_edge_cover_each_pixel_once() {
    // A turned square cut in two, in every direction.
    for degrees in 0..90 {
        let turn = |x: i32, y: i32| {
            let (sin, cos) = Angle::from_degrees(degrees).sin_cos();
            let [x, y] = [x, y].map(Fx::from_int);
            Vec2Fx::new(x.mul(cos).sub(y.mul(sin)), x.mul(sin).add(y.mul(cos)))
        };
        let points = vec![turn(-9, -9), turn(9, -9), turn(9, 9), turn(-9, 9)];
        let half = |indices| DrawItem::Polygon {
            origin: at(0, 0),
            points: points.clone(),
            indices,
            color: BLACK,
            layer: 0,
        };
        let whole = renderer(Space::World, [32, 32], vec![half(vec![0, 1, 2, 0, 2, 3])]);
        let blacks = text(whole.frame()).concat().matches('#').count();
        assert_eq!(whole.work().pixels as usize, blacks, "{degrees}");
        assert!((312..=336).contains(&blacks), "{degrees}: {blacks}");
        // The same square as one turned box.
        let square = DrawItem::RectEx {
            center: at(0, 0),
            half: v(3, 9),
            angle: Angle::from_degrees(degrees),
            scale: v(3, 1),
            color: Color::Rgba(BLACK),
        };
        let square = renderer(Space::World, [32, 32], vec![square]);
        let (a, b) = (text(square.frame()).concat(), text(whole.frame()).concat());
        let off = a.chars().zip(b.chars()).filter(|(a, b)| a != b).count();
        assert!(off <= 8, "{degrees}: {off}");
    }
}

#[test]
fn a_thin_line_has_no_holes_and_nothing_is_no_line() {
    for (x, y) in [(30, 0), (30, 7), (30, 29), (13, 30), (0, 30), (-30, 11)] {
        let points = vec![v(-x / 2, -y / 2), v(x / 2, y / 2)];
        let r = renderer(
            Space::World,
            [32, 32],
            vec![line(at(0, 0), points, false, Fx::ratio(1, 9), BLACK)],
        );
        let rows = text(r.frame());
        let along = if x.abs() > y.abs() {
            (0..32)
                .filter(|c| rows.iter().any(|r| r.as_bytes()[*c] == b'#'))
                .count()
        } else {
            rows.iter().filter(|r| r.contains('#')).count()
        };
        assert!(along >= 29, "{x}, {y}: {rows:#?}");
    }
    let dots = vec![v(1, 1), v(1, 1)];
    let none = |width| line(at(0, 0), vec![v(0, 0), v(9, 9)], false, width, BLACK);
    let items = vec![
        none(Fx::ZERO),
        none(-Fx::ONE),
        line(at(0, 0), dots, true, Fx::ONE, BLACK),
        line(at(0, 0), vec![], true, Fx::ONE, BLACK),
        line(at(0, 0), vec![v(3, 3)], true, Fx::ONE, BLACK),
    ];
    let r = renderer(Space::World, [32, 32], items);
    assert_eq!(r.work().pixels, 0);
}

#[test]
fn a_broken_polygon_draws_the_triangles_it_can() {
    let points = vec![v(0, 0), v(8, 0), v(8, 8)];
    let item = DrawItem::Polygon {
        origin: at(0, 0),
        points,
        indices: vec![0, 1, 9, 0, 1, 2, 0, 1],
        color: BLACK,
        layer: 0,
    };
    let r = renderer(Space::World, [32, 32], vec![item]);
    assert!((28..=36).contains(&r.work().pixels), "{}", r.work().pixels);
}

#[test]
fn enormous_shapes_do_not_overflow() {
    let big = Fx(i32::MAX);
    let items = vec![
        ellipse(at(-9, 0), Vec2Fx::new(big, big), grey(90)),
        line(
            at(0, 0),
            vec![Vec2Fx::new(-big, -big), Vec2Fx::new(big, big)],
            true,
            big,
            BLACK,
        ),
        DrawItem::RectEx {
            center: at(0, 0),
            half: Vec2Fx::new(big, big),
            angle: Angle::from_degrees(30),
            scale: Vec2Fx::new(big, big),
            color: Color::Black,
        },
        DrawItem::Number {
            pos: at(0, 0),
            value: 77,
            digit_height: big,
            color: Color::Black,
        },
    ];
    for size in [[32, 32], [1, 1], [400, 240]] {
        let r = renderer(Space::World, size, items.clone());
        assert_eq!(r.report().found().count(), 0);
    }
}

#[test]
fn what_has_no_way_to_be_shown_is_named() {
    let target = DrawItem::Target {
        center: at(0, 0),
        half: v(4, 4),
        target: game::render::TargetId(0),
        source: None,
        angle: Angle::ZERO,
        flip_x: false,
        flip_y: false,
        tint: BLACK,
        layer: 0,
    };
    let r = renderer(Space::World, [32, 32], vec![target]);
    assert_eq!(r.report().found().collect::<Vec<_>>(), [(Kind::Target, 1)]);
}

#[test]
fn a_page_of_shapes() {
    let star: Vec<Vec2Fx> = (0..10)
        .map(|i| {
            let (sin, cos) = Angle::from_degrees(90 + 36 * i).sin_cos();
            let r = Fx::from_int(if i % 2 == 0 { 34 } else { 14 });
            Vec2Fx::new(cos.mul(r), sin.mul(r))
        })
        .collect();
    let fan = (0..10).flat_map(|i| [10, i, (i + 1) % 10]).collect();
    let filled = star.iter().copied().chain([v(0, 0)]).collect();
    let boxed = |x, degrees, light| DrawItem::RectEx {
        center: at(x, -70),
        half: v(20, 9),
        angle: Angle::from_degrees(degrees),
        scale: v(1, 2),
        color: Color::Rgba(grey(light)),
    };
    let mut items = vec![
        ellipse(at(-150, 70), v(40, 40), grey(200)),
        ellipse(at(-150, 70), v(30, 12), grey(60)),
        DrawItem::Circle {
            center: at(-60, 70),
            radius: Fx::from_int(30),
            color: Color::Orange,
        },
        DrawItem::Polygon {
            origin: at(30, 70),
            points: filled,
            indices: fan,
            color: grey(150),
            layer: 0,
        },
        line(at(120, 70), star.clone(), true, Fx::from_int(4), BLACK),
        line(
            at(120, 70),
            star,
            true,
            Fx::from_int(1),
            Rgba::rgb(255, 255, 255),
        ),
        boxed(-160, 0, 40),
        boxed(-100, 20, 90),
        boxed(-40, 45, 140),
        boxed(20, 100, 190),
        DrawItem::Number {
            pos: at(120, -70),
            value: 24680,
            digit_height: Fx::from_int(30),
            color: Color::Black,
        },
        line(
            at(0, 0),
            vec![v(-190, -10), v(-60, 10), v(40, -12), v(190, 8)],
            false,
            Fx::from_int(9),
            grey(110),
        ),
    ];
    for (i, width) in (0..5).zip([1, 1, 2, 3, 5]) {
        let (sin, cos) = Angle::from_degrees(12 + 18 * i).sin_cos();
        let end = Vec2Fx::new(cos.mul(Fx::from_int(40)), sin.mul(Fx::from_int(40)));
        items.push(line(
            at(150, -40),
            vec![v(0, 0), end],
            false,
            Fx::from_int(width),
            BLACK,
        ));
    }
    golden::check("shapes", renderer(Space::World, [400, 240], items).frame());
}
