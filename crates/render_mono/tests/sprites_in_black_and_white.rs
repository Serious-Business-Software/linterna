//! Sprites: their pixels, their patterns, mirrors, parts, tints, flashes and clips.

mod atlas;
mod golden;

use atlas::{Art, at, atlas, draw, half};
use game::one_bit::OneBit;
use game::{BlendMode, ClipRect, Color, DrawItem, DrawList, Rgba, SourceRect, Space, SpriteId};
use render_mono::{Frame, Kind, Renderer};

/// A black arrow on white with clear corners, 40 by 8, so it has more than one word a row.
fn arrow(x: u16, y: u16) -> [u8; 2] {
    let clear = x + y < 3 || x + y > 44;
    let ink = x < 20 && [0, 3, 6].contains(&y) || x > 30 && (x + y) % 5 < 2;
    [255 * u8::from(!ink), 255 * u8::from(!clear)]
}

fn sprite(id: SpriteId, x: i32, y: i32, size: [u16; 2]) -> DrawItem {
    DrawItem::Sprite {
        center: at(x, y),
        half: half(size[0], size[1]),
        sprite: id,
        frame: 0,
        flip_x: false,
        tint: Color::White,
        layer: 0,
    }
}

fn flipped(mut item: DrawItem) -> DrawItem {
    if let DrawItem::Sprite { flip_x, .. } | DrawItem::SpriteRect { flip_x, .. } = &mut item {
        *flip_x = true;
    }
    item
}

fn tinted(mut item: DrawItem, with: Color) -> DrawItem {
    if let DrawItem::Sprite { tint, .. } = &mut item {
        *tint = with;
    }
    item
}

/// Draws items over a black screen, so clear and white differ.
fn over_black(items: Vec<DrawItem>) -> Frame {
    let mut list = DrawList::default();
    let black = DrawItem::Rect {
        center: at(32, 16),
        half: half(64, 32),
        color: Color::Black,
    };
    list.push_in(Space::Screen, 0, false, black);
    for item in items {
        list.push_in(Space::Screen, 1, false, item);
    }
    shown(&list)
}

fn shown(list: &DrawList) -> Frame {
    let mut renderer = Renderer::new([64, 32], OneBit::PATTERN);
    draw(&mut renderer, list);
    assert_eq!(renderer.report().found().count(), 0);
    renderer.frame().clone()
}

/// The white pixels a drawing of `art` at `left`, `top` should have on black.
fn expect(left: i32, top: i32, art: impl Fn(u16, u16) -> [u8; 2]) -> Vec<(u16, u16)> {
    let pixels = (0..8).flat_map(|y| (0..40).map(move |x| (x, y)));
    let white = pixels.filter(|(x, y)| art(*x, *y) == [255, 255]);
    let moved = white.map(|(x, y)| (left + i32::from(x), top + i32::from(y)));
    moved
        .filter(|(x, y)| (0..64).contains(x) && (0..32).contains(y))
        .map(|(x, y)| (x as u16, y as u16))
        .collect()
}

fn whites(frame: &Frame) -> Vec<(u16, u16)> {
    let all = (0..32).flat_map(|y| (0..64).map(move |x| (x, y)));
    all.filter(|(x, y)| frame.white(*x, *y)).collect()
}

#[test]
fn black_and_white_art_is_copied_exactly_wherever_it_lands() {
    let id = atlas(&[Art::new([40, 8], 1, arrow)]);
    for x in -45..70 {
        let frame = over_black(vec![sprite(id, x + 20, 9, [40, 8])]);
        assert_eq!(whites(&frame), expect(x, 5, arrow), "{x}");
        let frame = over_black(vec![flipped(sprite(id, x + 20, 3, [40, 8]))]);
        assert_eq!(
            whites(&frame),
            expect(x, -1, |x, y| arrow(39 - x, y)),
            "mirrored, {x}"
        );
    }
}

#[test]
fn the_fast_way_and_the_slow_way_draw_the_same() {
    // The second sprite has one grey pixel outside the part that is drawn, so it is kept with its greys.
    let id = atlas(&[
        Art::new([40, 9], 1, arrow),
        Art::new(
            [40, 9],
            1,
            |x, y| if y == 8 { [90, 255] } else { arrow(x, y) },
        ),
    ]);
    let slow = SpriteId::new(id.atlas(), 1);
    let part = |sprite, x: i32, source: SourceRect| DrawItem::SpriteRect {
        center: at(x, 12),
        half: half(source.w, source.h),
        sprite,
        frame: 0,
        source,
        flip_x: false,
        tint: Color::White,
        layer: 0,
    };
    for (x, from) in (0..40).zip((0..8).cycle()) {
        let source = SourceRect::new(from, from / 3, 30, 5);
        let [fast_item, slow_item] = [id, slow].map(|s| part(s, x, source));
        assert_eq!(
            over_black(vec![fast_item.clone()]),
            over_black(vec![slow_item.clone()])
        );
        assert_eq!(
            over_black(vec![flipped(fast_item)]),
            over_black(vec![flipped(slow_item)])
        );
    }
}

#[test]
fn a_part_is_held_inside_the_image_and_stretching_repeats_pixels() {
    let id = atlas(&[Art::new([4, 4], 1, |x, y| [255 * u8::from(x == y), 255])]);
    let part = |source: SourceRect, w, h| DrawItem::SpriteRect {
        center: at(16, 16),
        half: half(w, h),
        sprite: id,
        frame: 0,
        source,
        flip_x: false,
        tint: Color::White,
        layer: 0,
    };
    let count = |item| whites(&over_black(vec![item])).len();
    assert_eq!(count(part(SourceRect::new(0, 0, 4, 4), 8, 12)), 4 * 2 * 3);
    assert_eq!(count(part(SourceRect::new(2, 2, 40, 40), 2, 2)), 2);
    assert_eq!(count(part(SourceRect::new(9, 0, 4, 4), 8, 8)), 0);
    assert_eq!(count(part(SourceRect::new(0, 0, 0, 4), 8, 8)), 0);
    assert_eq!(count(part(SourceRect::new(0, 0, 4, 4), 2, 2)), 2);
}

#[test]
fn a_moving_sprite_carries_its_pattern_and_the_ground_does_not_move_it() {
    let id = atlas(&[Art::new([13, 11], 1, |x, y| [(x * 15 + y * 5) as u8, 255])]);
    let seen = |x: i32, y: i32| {
        let mut list = DrawList::default();
        // An odd size has its middle on half a pixel.
        let mut item = sprite(id, x, y, [13, 11]);
        if let DrawItem::Sprite { center, .. } = &mut item {
            *center = center.offset(half(13, 11));
        }
        list.push_in(Space::Screen, 1, false, item);
        let frame = shown(&list);
        (0..11)
            .flat_map(|r| (0..13).map(move |c| (c, r)))
            .map(|(c, r)| frame.white(x as u16 + c, y as u16 + r))
            .collect::<Vec<_>>()
    };
    let first = seen(0, 0);
    assert!(first.contains(&true) && first.contains(&false));
    for (x, y) in [(1, 0), (0, 1), (7, 3), (50, 20)] {
        assert_eq!(seen(x, y), first, "{x}, {y}");
    }
}

#[test]
fn tints_flashes_alpha_and_blends_change_what_is_drawn() {
    let id = atlas(&[Art::new([8, 8], 1, |x, _| [255 * u8::from(x < 4), 255])]);
    let one = |tint| whites(&over_black(vec![tinted(sprite(id, 8, 8, [8, 8]), tint)])).len();
    let grey = Color::Rgba(Rgba::rgb(128, 128, 128));
    assert_eq!(
        [Color::White, grey, Color::Black, Color::Clear].map(one),
        [32, 16, 0, 0]
    );
    assert_eq!(one(Color::Rgba(Rgba::new(255, 255, 255, 128))), 16);

    let pushed = |push: &dyn Fn(&mut DrawList, DrawItem)| {
        let mut list = DrawList::default();
        push(&mut list, sprite(id, 8, 8, [8, 8]));
        2048 - whites(&shown(&list)).len()
    };
    let flash = |to: Rgba| pushed(&|l, i| l.push_flashed(Space::Screen, 1, false, i, to));
    // On white: 32 black pixels, none in a white flash, all in a black one, half in half a white one.
    assert_eq!(pushed(&|l, i| l.push_in(Space::Screen, 1, false, i)), 32);
    assert_eq!(flash(Rgba::rgb(255, 255, 255)), 0);
    assert_eq!(flash(Rgba::rgb(0, 0, 0)), 64);
    assert_eq!(flash(Rgba::new(255, 255, 255, 128)), 16);
    let blend = |b| pushed(&|l, i| l.push_blended(Space::Screen, 1, false, i, b));
    assert_eq!([BlendMode::Add, BlendMode::Multiply].map(blend), [0, 32]);
    let clip = ClipRect::new(0, 0, 10, 8);
    assert_eq!(pushed(&|l, i| l.push_clipped(1, false, i, clip)), 2 * 4);
}

#[test]
fn a_page_of_sprites() {
    let ball = |x: u16, y: u16| {
        let [dx, dy] = [x, y].map(|v| i32::from(v) * 2 - 47);
        let far = dx * dx + dy * dy;
        let light = (260 - ((dx + 16) * (dx + 16) + (dy + 16) * (dy + 16)) / 16).clamp(0, 255);
        [light as u8, 255 * u8::from(far < 47 * 47)]
    };
    let brick = |x: u16, y: u16| {
        let joint = y % 8 == 7 || (x + if y < 8 { 0 } else { 8 }) % 16 == 15;
        [if joint { 255 } else { 0 }, 255]
    };
    let id = atlas(&[
        Art::new([48, 48], 1, ball),
        Art::new([16, 16], 1, brick),
        Art::new([40, 8], 1, arrow),
    ]);
    let [ball, brick, arrow] = [0, 1, 2].map(|i| SpriteId::new(id.atlas(), i));
    let mut list = DrawList::default();
    let mut put = |item| list.push_in(Space::Screen, 1, false, item);
    (0..25).for_each(|i| put(sprite(brick, 8 + 16 * i, 232, [16, 16])));
    put(sprite(ball, 40, 60, [48, 48]));
    put(sprite(ball, 130, 60, [96, 96]));
    put(sprite(ball, 210, 60, [24, 24]));
    put(tinted(
        sprite(ball, 270, 60, [48, 48]),
        Color::Rgba(Rgba::rgb(150, 150, 150)),
    ));
    put(tinted(
        sprite(ball, 340, 60, [48, 48]),
        Color::Rgba(Rgba::new(255, 255, 255, 120)),
    ));
    put(sprite(arrow, 60, 150, [80, 16]));
    put(flipped(sprite(arrow, 60, 180, [80, 16])));
    put(sprite(arrow, 160, 160, [40, 8]));
    put(tinted(sprite(arrow, 160, 180, [40, 8]), Color::Gray));
    put(sprite(brick, 280, 170, [96, 64]));
    let mut renderer = Renderer::new([400, 240], OneBit::PATTERN);
    draw(&mut renderer, &list);
    golden::check("sprites", renderer.frame());
    assert_eq!(renderer.report().count(Kind::Image), 0);
}
