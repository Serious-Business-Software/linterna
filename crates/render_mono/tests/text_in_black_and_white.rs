//! Text: laid out as the engine lays it out, sharp at its own size, and never a pattern.

mod atlas;
mod golden;

use atlas::{at, draw};
use fixed::Fx;
use game::one_bit::OneBit;
use game::text::{Align, FontAsset, FontId};
use game::{Color, DrawItem, DrawList, Rgba, Space, TextEffect};
use render_mono::{Frame, Kind, Renderer};

fn words(text: &str, x: i32, y: i32, px: u16) -> DrawItem {
    DrawItem::Text {
        pos: at(x, y),
        text: text.into(),
        font: FontId::DEFAULT,
        px,
        color: Color::Black,
        align: Align::Left,
        max_width: None,
        layer: 0,
    }
}

fn styled(item: DrawItem, effect: TextEffect) -> DrawItem {
    let DrawItem::Text {
        pos,
        text,
        font,
        px,
        color,
        align,
        max_width,
        layer,
    } = item
    else {
        return item;
    };
    DrawItem::StyledText {
        pos,
        text,
        font,
        px,
        color,
        align,
        max_width,
        layer,
        effect,
    }
}

fn page(space: Space, items: Vec<DrawItem>) -> Renderer {
    let mut list = DrawList::default();
    items
        .into_iter()
        .for_each(|item| list.push_in(space, 1, false, item));
    let mut renderer = Renderer::new([200, 32], OneBit::PATTERN);
    draw(&mut renderer, &list);
    renderer
}

fn blacks(frame: &Frame) -> Vec<(u16, u16)> {
    let [w, h] = frame.size();
    let all = (0..h).flat_map(|y| (0..w).map(move |x| (x, y)));
    all.filter(|(x, y)| !frame.white(*x, *y)).collect()
}

/// The pixels of the default font's own bitmaps, laid out by the engine at `x`, `y`.
fn expected(text: &str, x: i32, y: i32, px: u16) -> Vec<(u16, u16)> {
    let file = std::io::Cursor::new(game::text::DEFAULT_FONT_ATLAS);
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut ink = vec![0; reader.output_buffer_size()];
    let wide = reader.next_frame(&mut ink).unwrap().width;
    let laid = FontId::DEFAULT.layout(px, text, None, Align::Left).unwrap();
    let round = |v: Fx| (v.raw() + 0x8000) >> 16;
    let mut out = Vec::new();
    for g in laid.glyphs {
        for (gx, gy) in (0..g.height).flat_map(|gy| (0..g.width).map(move |gx| (gx, gy))) {
            if ink[((g.atlas[1] + gy) * wide + g.atlas[0] + gx) as usize] >= 128 {
                let at = [x + round(g.x) + gx as i32, y + round(g.y) + gy as i32];
                out.push((at[1] as u16, at[0] as u16));
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out.into_iter().map(|(y, x)| (x, y)).collect()
}

#[test]
fn text_at_a_packed_size_is_the_fonts_own_pixels() {
    for (px, text) in [
        (12, "The quick brown fox, 0123"),
        (16, "Jumps over AWAY"),
        (24, "Lazy dog"),
    ] {
        for x in [0, 5, 31] {
            let r = page(Space::Screen, vec![words(text, x, 2, px)]);
            assert_eq!(blacks(r.frame()), expected(text, x, 2, px), "{text} at {x}");
            assert_eq!(r.report().found().count(), 0);
        }
        // The world's middle is the screen's, and a unit is a pixel in this view.
        let r = page(Space::World, vec![words(text, -95, 14, px)]);
        assert_eq!(
            blacks(r.frame()),
            expected(text, 5, 2, px),
            "{text} in the world"
        );
    }
}

#[test]
fn other_sizes_are_stretched_and_lines_wrap_and_align() {
    let wide = |px| {
        let r = page(Space::Screen, vec![words("Hill", 0, 0, px)]);
        let xs = blacks(r.frame()).into_iter().map(|(x, _)| x);
        f64::from(xs.max().unwrap()) / f64::from(px)
    };
    let sizes = [12, 14, 18, 22, 27].map(wide);
    assert!(
        sizes.iter().all(|w| (w - sizes[0]).abs() < 0.12),
        "{sizes:?}"
    );

    let placed = |how| {
        let mut item = words("ab cd", 100, 0, 12);
        if let DrawItem::Text {
            align, max_width, ..
        } = &mut item
        {
            (*align, *max_width) = (how, Some(Fx::from_int(20)));
        }
        let seen = blacks(page(Space::Screen, vec![item]).frame());
        let (xs, ys): (Vec<u16>, Vec<u16>) = seen.into_iter().unzip();
        assert!(ys.iter().max() > Some(&14), "two lines");
        (*xs.iter().min().unwrap(), *xs.iter().max().unwrap())
    };
    let [left, center, right] = [Align::Left, Align::Center, Align::Right].map(placed);
    assert!(left.0 >= 100 && left.1 < 120, "{left:?}");
    assert!(center.0 >= 90 && center.1 < 110, "{center:?}");
    assert!(right.0 >= 80 && right.1 < 100, "{right:?}");
}

#[test]
fn letters_are_black_or_white_never_a_pattern() {
    let count = |color| {
        let mut item = words("Mmm", 3, 3, 20);
        if let DrawItem::Text { color: c, .. } = &mut item {
            *c = color;
        }
        blacks(page(Space::Screen, vec![item]).frame()).len()
    };
    let all = count(Color::Black);
    assert!(all > 100);
    assert_eq!(count(Color::Rgba(Rgba::rgb(127, 127, 127))), all);
    assert_eq!(count(Color::Rgba(Rgba::rgb(128, 128, 128))), 0);
    assert_eq!(count(Color::Rgba(Rgba::new(0, 0, 0, 128))), all);
    assert_eq!(count(Color::Rgba(Rgba::new(0, 0, 0, 127))), 0);
    assert_eq!(count(Color::Clear), 0);
}

#[test]
fn an_outline_and_a_shadow_go_under_the_letters() {
    let mut inside = words("Hi", 20, 4, 24);
    if let DrawItem::Text { color, .. } = &mut inside {
        *color = Color::White;
    }
    let rim = |width| TextEffect::Outline {
        color: Color::Black,
        width,
    };
    let outlined = blacks(page(Space::Screen, vec![styled(inside.clone(), rim(1))]).frame());
    let letters = blacks(page(Space::Screen, vec![words("Hi", 20, 4, 24)]).frame());
    assert!(outlined.len() > 40);
    assert!(
        letters.iter().all(|p| !outlined.contains(p)),
        "the letters are on top"
    );
    let beside = |(x, y): &(u16, u16)| {
        let near = |(a, b): &(u16, u16)| a.abs_diff(*x) <= 1 && b.abs_diff(*y) <= 1;
        letters.iter().any(near)
    };
    assert!(outlined.iter().all(beside));

    let offset = [3, -2];
    let shadow = TextEffect::Shadow {
        color: Color::Black,
        offset,
    };
    let shadowed = blacks(page(Space::Screen, vec![styled(inside, shadow)]).frame());
    let moved: Vec<_> = letters.iter().map(|(x, y)| (x + 3, y - 2)).collect();
    let want: Vec<_> = moved.into_iter().filter(|p| !letters.contains(p)).collect();
    assert_eq!(shadowed, want);
}

#[test]
fn a_fallback_draws_what_the_first_font_lacks_and_broken_fonts_are_named() {
    static BROKEN: FontAsset = FontAsset::new(game::text::DEFAULT_FONT_JSON, b"not a picture");
    static HALF: FontAsset = FontAsset::new(
        r#"{"name":"half","replacement":"?","atlas":[1024,706],"sizes":[{"px":16,"ascent_q16":983040,"descent_q16":-262144,"line_height_q16":1310720,"glyphs":[[63,0,0,0,0,0,0,0]]}]}"#,
        game::text::DEFAULT_FONT_ATLAS,
    );
    let in_font = |font, px| {
        let mut item = words("Ab", 3, 3, px);
        if let DrawItem::Text { font: f, .. } = &mut item {
            *f = font;
        }
        let r = page(Space::Screen, vec![item]);
        (blacks(r.frame()).len(), r.report().count(Kind::Text))
    };
    let (plain, _) = in_font(FontId::DEFAULT, 16);
    assert_eq!(in_font(FontId::new(&HALF), 16), (0, 0));
    const BOTH: &[&FontAsset] = &[&game::text::DEFAULT_FONT];
    let with_fallback = FontId::new(&HALF).with_fallbacks(BOTH);
    assert_eq!(in_font(with_fallback, 16), (plain, 0));
    assert_eq!(in_font(FontId::new(&BROKEN), 16), (0, 1));
    assert_eq!(in_font(FontId::DEFAULT, 0), (0, 1));
    // Enormous text is slow to see and no trouble to draw.
    assert_eq!(in_font(FontId::DEFAULT, u16::MAX).1, 0);
}

#[test]
fn a_font_is_kept_at_one_bit_a_pixel() {
    static OWN: FontAsset = FontAsset::new(
        game::text::DEFAULT_FONT_JSON,
        game::text::DEFAULT_FONT_ATLAS,
    );
    let mut renderer = Renderer::new([200, 32], OneBit::PATTERN);
    renderer.warm_font(FontId::new(&OWN));
    draw(&mut renderer, &DrawList::default());
    assert_eq!(renderer.report().memory, 1024 / 8 * 706);
}

#[test]
fn a_page_of_text() {
    let mut list = DrawList::default();
    let mut put = |item| list.push_in(Space::Screen, 1, false, item);
    let mut y = 4;
    for px in [12, 14, 16, 18, 20, 24, 32] {
        put(words("Sphinx of black quartz, judge 0123456789", 6, y, px));
        y += i32::from(px) * 5 / 4 + 1;
    }
    let outlined = |color, rim, x| {
        let mut item = words("Score 1200", x, 186, 32);
        if let DrawItem::Text { color: c, .. } = &mut item {
            *c = color;
        }
        styled(
            item,
            TextEffect::Outline {
                color: rim,
                width: 2,
            },
        )
    };
    put(outlined(Color::White, Color::Black, 10));
    let shadow = TextEffect::Shadow {
        color: Color::Black,
        offset: [2, 2],
    };
    put(styled(words("Shadow", 220, 186, 32), shadow));
    let mut renderer = Renderer::new([400, 240], OneBit::PATTERN);
    draw(&mut renderer, &list);
    golden::check("text", renderer.frame());
}
