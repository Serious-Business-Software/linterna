//! A capture description gives a text item the bounds of its text box, then lists its text, size and laid-out
//! lines with their widths, so an agent can read what is on screen without the image.

use fixed::{Fx, WorldPos};
use game::text::{Align, FontId};
use game::{Color, DrawItem, DrawList, Space};
use render::capture::describe;

fn text(x: i32, y: i32, s: &str, align: Align, max: Option<i32>) -> DrawItem {
    DrawItem::Text {
        pos: WorldPos::from_units(Fx::from_int(x), Fx::from_int(y)),
        text: s.to_string(),
        font: FontId::DEFAULT,
        px: 16,
        color: Color::White,
        align,
        max_width: max.map(Fx::from_int),
        layer: 0,
    }
}

fn r(v: f64) -> String {
    format!("{:.2}", (v * 100.0).round() / 100.0 + 0.0)
}

fn fx(v: Fx) -> f64 {
    f64::from(v.0) / 65536.0
}

#[test]
fn a_screen_text_item_lists_its_box_and_lines() {
    let s = "A wanderer caught you. Press Space to try again.";
    let mut list = DrawList::default();
    list.push_in(
        Space::Screen,
        7,
        false,
        text(640, 300, s, Align::Center, Some(200)),
    );
    let laid = FontId::DEFAULT
        .layout(16, s, Some(Fx::from_int(200)), Align::Center)
        .unwrap();
    assert_eq!(laid.lines.len(), 2);
    let chars: Vec<char> = s.chars().collect();
    let lines: Vec<String> = laid
        .lines
        .iter()
        .map(|l| {
            let t: String = chars[l.start..l.end].iter().collect();
            format!("{t:?} {}", r(fx(l.width)))
        })
        .collect();
    let want = format!(
        "1 draw item; id 7 (screen): x 540.00..740.00, y 300.00..{}; text id 7 (screen): 16 px, {s:?} in 2 lines: {}",
        r(300.0 + fx(laid.height)),
        lines.join(", ")
    );
    assert_eq!(describe(&list), want);
}

#[test]
fn a_world_text_box_hangs_down_and_one_line_is_singular() {
    let mut list = DrawList::default();
    list.push(3, false, text(10, 20, "Hi", Align::Right, None));
    let laid = FontId::DEFAULT
        .layout(16, "Hi", None, Align::Right)
        .unwrap();
    let (w, h) = (fx(laid.width), fx(laid.height));
    let want = format!(
        "1 draw item; id 3: x {}..10.00, y {}..20.00; text id 3: 16 px, \"Hi\" in 1 line: \"Hi\" {}",
        r(10.0 - w),
        r(20.0 - h),
        r(w)
    );
    assert_eq!(describe(&list), want);
}

#[test]
fn a_size_the_font_lacks_is_said_so() {
    let sized = |px_wanted: u16| {
        let mut item = text(0, 0, "Hi", Align::Left, None);
        if let DrawItem::Text { px, .. } = &mut item {
            *px = px_wanted;
        }
        let mut list = DrawList::default();
        list.push(4, false, item);
        describe(&list)
    };
    // 17 px draws from the nearest packed size, 16 px, scaled.
    let laid = FontId::DEFAULT.layout(16, "Hi", None, Align::Left).unwrap();
    let k = 17.0 / 16.0;
    let (w, h) = (fx(laid.width) * k, fx(laid.height) * k);
    let want = format!(
        "1 draw item; id 4: x 0.00..{}, y {}..0.00; text id 4: 17 px, \"Hi\" in 1 line (scaled from 16 px): \"Hi\" {}",
        r(w),
        r(-h),
        r(w)
    );
    assert_eq!(sized(17), want);
    assert_eq!(
        sized(0),
        "1 draw item; id 4: x 0.00..0.00, y 0.00..0.00; text id 4: 0 px, \"Hi\" not drawn: the font has no size to draw 0 px from"
    );
}
