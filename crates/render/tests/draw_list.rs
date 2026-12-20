use fixed::{Fx, Vec2Fx, WorldPos};
use game::{Color, DrawItem, DrawList, View};
use render::draw_list::{build_draw_list, camera_for_view};
use render::gpu::Gpu;
use render::instance::SpriteInstance;
use render::pipeline::{CLEAR_COLOR, OFFSCREEN_FORMAT, SpriteRenderer, render_offscreen};
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [640, 360];

fn units(n: i32) -> Fx {
    Fx::from_int(n)
}

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(units(x), units(y))
}

fn view() -> View {
    View {
        center: pos(0, 0),
        half_height: units(9),
    }
}

fn render(list: &DrawList, prev: &DrawList, t: f32) -> RgbaImage {
    let gpu = Gpu::new_headless().expect("gpu");
    let mut renderer = SpriteRenderer::new(&gpu, OFFSCREEN_FORMAT);
    let camera = camera_for_view(&view(), SIZE[0] as f32 / SIZE[1] as f32);
    let mut out = Vec::new();
    build_draw_list(prev, list, t, &camera, &mut out);
    render_offscreen(&gpu, &mut renderer, SIZE, &camera, &out).unwrap()
}

fn srgb_byte(linear: f64) -> u8 {
    let s = if linear <= 0.0031308 {
        linear * 12.92
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round() as u8
}

fn is_clear(p: [u8; 4]) -> bool {
    let c = [
        srgb_byte(CLEAR_COLOR[0]),
        srgb_byte(CLEAR_COLOR[1]),
        srgb_byte(CLEAR_COLOR[2]),
    ];
    (0..3).all(|i| p[i].abs_diff(c[i]) <= 2)
}

fn lit_in(image: &RgbaImage, xs: std::ops::Range<u32>, ys: std::ops::Range<u32>) -> usize {
    ys.flat_map(|y| xs.clone().map(move |x| (x, y)))
        .filter(|&(x, y)| !is_clear(image.pixel(x, y)))
        .count()
}

#[test]
fn the_instance_is_still_sixteen_bytes() {
    assert_eq!(std::mem::size_of::<SpriteInstance>(), 16);
}

#[test]
fn the_camera_keeps_square_pixels_and_fits_the_16_by_9_box() {
    let wide = camera_for_view(&view(), 16.0 / 9.0);
    assert_eq!(wide.half_extent_units[1], 9.0);
    assert!((wide.half_extent_units[0] - 16.0).abs() < 1e-4);
    let ultra = camera_for_view(&view(), 3.0);
    assert_eq!(ultra.half_extent_units, [27.0, 9.0]);
    // Narrower than 16:9: both extents grow so the 16:9 box still fits and pixels stay square.
    let narrow = camera_for_view(&view(), 1.0);
    assert!((narrow.half_extent_units[0] - 16.0).abs() < 1e-4);
    assert!((narrow.half_extent_units[1] - 16.0).abs() < 1e-4);
}

#[test]
fn a_green_rect_fills_its_half_size_and_no_more() {
    let mut list = DrawList::default();
    list.push(
        1,
        false,
        DrawItem::Rect {
            center: pos(0, 0),
            half: Vec2Fx::new(units(1), units(2)),
            color: Color::Green,
        },
    );
    let image = render(&list, &DrawList::default(), 1.0);
    let [w, h] = SIZE;
    let c = image.pixel(w / 2, h / 2);
    assert!(
        c[1] > c[0] + 60 && c[1] > c[2] + 60,
        "centre {c:?} should be green"
    );
    assert!(is_clear(image.pixel(w / 2 + 30, h / 2)), "1.5 units right");
    let up = image.pixel(w / 2, h / 2 - 30);
    assert!(up[1] > up[0] + 60, "1.5 units up {up:?} should be green");
}

#[test]
fn a_number_lights_both_digit_cells_and_leaves_the_gap_clear() {
    let mut list = DrawList::default();
    list.push(
        1,
        false,
        DrawItem::Number {
            pos: pos(0, 0),
            value: 42,
            digit_height: units(4),
            color: Color::White,
        },
    );
    let image = render(&list, &DrawList::default(), 1.0);
    // 20 px per unit; digits are 2.4 units wide with centres at -1.6 and +1.6, gap from -0.4 to +0.4.
    assert!(lit_in(&image, 264..312, 140..220) > 100);
    assert!(lit_in(&image, 328..376, 140..220) > 100);
    assert_eq!(lit_in(&image, 314..326, 140..220), 0);
    assert_eq!(lit_in(&image, 0..250, 0..360), 0);
}

#[test]
fn snap_draws_at_the_current_position_and_otherwise_interpolates() {
    let circle = |x: i32| DrawItem::Circle {
        center: pos(x, 0),
        radius: Fx(32768),
        color: Color::Red,
    };
    let mut prev = DrawList::default();
    prev.push(7, false, circle(0));
    let mut smooth = DrawList::default();
    smooth.push(7, false, circle(4));
    let mut snapped = DrawList::default();
    snapped.push(7, true, circle(4));
    // 20 px per unit: x = 2 is pixel 360, x = 4 is pixel 400.
    let mid = render(&smooth, &prev, 0.5);
    assert!(!is_clear(mid.pixel(360, 180)));
    assert!(is_clear(mid.pixel(400, 180)));
    let snap = render(&snapped, &prev, 0.5);
    assert!(is_clear(snap.pixel(360, 180)));
    assert!(!is_clear(snap.pixel(400, 180)));
}

#[test]
fn items_are_culled_ordered_and_clear_items_are_skipped() {
    let rect = |x: i32, color| DrawItem::Rect {
        center: pos(x, 0),
        half: Vec2Fx::new(units(1), units(1)),
        color,
    };
    let mut list = DrawList::default();
    list.push(1, false, rect(-3, Color::Red));
    list.push(2, false, rect(500, Color::Red));
    list.push(3, false, rect(0, Color::Clear));
    list.push(4, false, rect(3, Color::Blue));
    let camera = camera_for_view(&view(), 16.0 / 9.0);
    let mut out = Vec::new();
    build_draw_list(&DrawList::default(), &list, 1.0, &camera, &mut out);
    assert_eq!(out.len(), 2);
    assert_eq!(out[0].pos, [-3.0, 0.0]);
    assert_eq!(out[1].pos, [3.0, 0.0]);
    assert_eq!(out[0].tint(), Color::Red.palette_index().unwrap());
    assert_eq!(out[1].tint(), Color::Blue.palette_index().unwrap());
}
