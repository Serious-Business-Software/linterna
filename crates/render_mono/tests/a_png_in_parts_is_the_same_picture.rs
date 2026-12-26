//! A PNG may cut its pixels into parts anywhere, some of them empty, with other chunks between; the picture is the same.

mod atlas;

use atlas::{Art, atlas, place};
use game::one_bit::OneBit;
use game::{Atlas, SpriteId};
use render_mono::{Frame, Kind, Renderer};

fn chunk(kind: &[u8], data: &[u8]) -> Vec<u8> {
    let long = (data.len() as u32).to_be_bytes();
    // The reader does not check the sum at the end.
    [&long[..], kind, data, &[0; 4]].concat()
}

/// `file` with its pixels in parts of `step` bytes, an empty one after each, and without the parts past `keep`.
fn cut(file: &[u8], step: usize, keep: usize) -> Vec<u8> {
    let (mut out, mut rest) = (file[..8].to_vec(), &file[8..]);
    let mut pixels = Vec::new();
    while !rest.is_empty() {
        let long = u32::from_be_bytes(rest[..4].try_into().unwrap()) as usize;
        let (kind, data) = (&rest[4..8], &rest[8..8 + long]);
        match kind {
            b"IDAT" => pixels.extend_from_slice(data),
            b"IEND" => {}
            _ => out.extend(chunk(kind, data)),
        }
        rest = &rest[long + 12..];
    }
    for part in pixels.chunks(step).take(keep) {
        out.extend(chunk(b"IDAT", part));
        out.extend(chunk(b"IDAT", &[]));
        out.extend(chunk(b"tEXt", b"between"));
    }
    out.extend(chunk(b"IEND", &[]));
    out
}

fn with_page(sprite: SpriteId, page: Vec<u8>) -> SpriteId {
    let pages: Vec<&'static [u8]> = vec![page.leak()];
    let atlas = Box::leak(Box::new(Atlas {
        pages: pages.leak(),
        rects: sprite.atlas().rects,
        sprites: sprite.atlas().sprites,
    }));
    SpriteId::new(atlas, 0)
}

/// The picture, and how many images were missing from it.
fn drawn(sprite: SpriteId) -> (Frame, u32) {
    let mut renderer = Renderer::new([64, 48], OneBit::PATTERN);
    place(&mut renderer, [64, 48], sprite, 0);
    (
        renderer.frame().clone(),
        renderer.report().count(Kind::Image),
    )
}

fn art() -> SpriteId {
    atlas(&[Art::new([50, 40], 1, |x, y| {
        [(x * 5 + y * 3) as u8, 255 * u8::from((x * y) % 7 > 1)]
    })])
}

#[test]
fn the_parts_of_a_png_may_end_anywhere() {
    let whole = art();
    let (picture, missing) = drawn(whole);
    assert_eq!(missing, 0);
    assert_ne!(picture, drawn(with_page(whole, Vec::new())).0);
    for step in [1, 2, 7, 64, usize::MAX] {
        let parts = with_page(whole, cut(whole.atlas().pages[0], step, usize::MAX));
        assert_eq!(drawn(parts), (picture.clone(), 0), "{step}");
    }
}

#[test]
fn a_png_that_ends_between_two_parts_draws_nothing() {
    let whole = art();
    let blank = drawn(with_page(whole, Vec::new()));
    assert_eq!(blank.1, 1);
    for keep in [0, 1, 20] {
        let short = with_page(whole, cut(whole.atlas().pages[0], 7, keep));
        assert_eq!(drawn(short), blank, "{keep}");
    }
}
