//! CL contract test 5: text and a text outline in `Color::Rgba` draw in that colour. Glyph edges are partly covered,
//! so each check looks for fully covered pixels of the colour inside the text's box. `#3a7f20` and `#7a3fd0` are far
//! from every palette entry, so the nearest-palette fallback of the parent cannot pass.

use fixed::{Fx, WorldPos};
use game::text::{Align, FontId};
use game::{Color, DrawItem, DrawList, Rgba, Space, TextEffect, View};
use render::capture::Capturer;
use render::readback::RgbaImage;

/// The virtual screen one to one, so every glyph texel lands on one pixel.
const SIZE: [u32; 2] = [1280, 720];
const GREEN: Rgba = Rgba::rgb(0x3a, 0x7f, 0x20);
const VIOLET: Rgba = Rgba::rgb(0x7a, 0x3f, 0xd0);

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn capture(item: DrawItem) -> RgbaImage {
    let mut list = DrawList::default();
    list.push_in(Space::Screen, 1, false, item);
    let view = View {
        center: pos(0, 0),
        half_height: Fx::from_int(9),
    };
    let black = render::pipeline::clear_color(Some(Color::Black));
    Capturer::new()
        .expect("gpu")
        .capture_clear(&list, &view, SIZE, black)
        .unwrap()
}

/// How many pixels in the box from (x0, y0) to (x1, y1) show `c` within 3 per channel.
fn count(image: &RgbaImage, [x0, y0, x1, y1]: [u32; 4], c: Rgba) -> usize {
    let mut n = 0;
    for y in y0..y1 {
        for x in x0..x1 {
            let p = image.pixel(x, y);
            if p[0].abs_diff(c.r) <= 3 && p[1].abs_diff(c.g) <= 3 && p[2].abs_diff(c.b) <= 3 {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn text_in_a_custom_colour_draws_in_it() {
    let item = DrawItem::Text {
        pos: pos(400, 300),
        text: "HIM".to_string(),
        font: FontId::DEFAULT,
        px: 48,
        color: Color::Rgba(GREEN),
        align: Align::Left,
        max_width: None,
        layer: 1,
    };
    let image = capture(item);
    let n = count(&image, [380, 180, 900, 460], GREEN);
    assert!(n > 50, "{n} pixels in the colour");
}

#[test]
fn a_custom_outline_draws_in_its_colour() {
    let item = DrawItem::StyledText {
        pos: pos(400, 300),
        text: "HIM".to_string(),
        font: FontId::DEFAULT,
        px: 48,
        color: Color::Rgba(GREEN),
        align: Align::Left,
        max_width: None,
        effect: TextEffect::Outline {
            color: Color::Rgba(VIOLET),
            width: 3,
        },
        layer: 1,
    };
    let image = capture(item);
    let box_ = [370, 170, 920, 470];
    assert!(
        count(&image, box_, VIOLET) > 100,
        "{} outline pixels",
        count(&image, box_, VIOLET)
    );
    assert!(
        count(&image, box_, GREEN) > 100,
        "{} letter pixels",
        count(&image, box_, GREEN)
    );
}

#[test]
fn invisible_custom_text_draws_nothing() {
    let item = DrawItem::Text {
        pos: pos(400, 300),
        text: "HIM".to_string(),
        font: FontId::DEFAULT,
        px: 48,
        color: Color::Rgba(GREEN.with_alpha(0)),
        align: Align::Left,
        max_width: None,
        layer: 1,
    };
    let image = capture(item);
    let black = Rgba::rgb(10, 10, 12);
    assert_eq!(count(&image, [380, 180, 900, 460], black), 520 * 280);
}
