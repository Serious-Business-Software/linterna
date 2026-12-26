//! The layout of a frame's bytes, and how greys become black and white.

use game::one_bit::{OneBit, Tone};
use game::{Color, DrawList, Rgba, View};
use render_mono::{Frame, Renderer, Scene};

/// A picture of nothing but `background`.
fn paper(look: OneBit, background: Option<Color>) -> Frame {
    let list = DrawList::default();
    let view = View {
        center: Default::default(),
        half_height: fixed::Fx::from_int(32),
    };
    let mut renderer = Renderer::new([64, 64], look);
    let scene = Scene {
        list: &list,
        view,
        background,
    };
    renderer.draw(&scene).clone()
}

fn grey(v: u8) -> Option<Color> {
    Some(Color::Rgba(Rgba::rgb(v, v, v)))
}

/// How many of the 64 pixels of one pattern are white.
fn whites(frame: &Frame) -> u32 {
    let at = |i: u16| u32::from(frame.white(i % 8, i / 8));
    (0..64).map(at).sum()
}

#[test]
fn a_row_of_400_pixels_is_52_bytes_with_the_left_pixel_on_top() {
    let frame = Frame::new([400, 240]);
    assert_eq!((frame.size(), frame.stride()), ([400, 240], 52));
    assert_eq!(frame.bytes().len(), 52 * 240);
    assert!(frame.white(0, 0) && frame.white(399, 239));
    assert!(!frame.white(400, 0) && !frame.white(0, 240));
    assert_eq!((frame.row(239).len(), frame.row(240).len()), (52, 0));
    // The first place of the pattern is the first to turn white.
    let half = paper(OneBit::PATTERN, grey(128));
    assert_eq!((half.row(0), half.row(1)), (&[0xaa; 8][..], &[0x55; 8][..]));
    assert!(half.white(0, 0) && !half.white(1, 0) && half.white(1, 1));
}

#[test]
fn nothing_under_the_picture_is_white_and_solid_colours_have_no_stray_pixels() {
    for look in [OneBit::PATTERN, OneBit::THRESHOLD] {
        assert_eq!(whites(&paper(look, None)), 64);
        assert_eq!(whites(&paper(look, grey(243))), 64);
        assert_eq!(whites(&paper(look, grey(12))), 0);
        assert_eq!(whites(&paper(look, Some(Color::Black))), 0);
        assert_eq!(whites(&paper(look, Some(Color::White))), 64);
    }
}

#[test]
fn a_pattern_gets_lighter_with_its_grey() {
    let tones: Vec<u32> = (0..=255)
        .map(|v| whites(&paper(OneBit::PATTERN, grey(v))))
        .collect();
    assert!(tones.windows(2).all(|w| w[0] <= w[1]), "{tones:?}");
    assert_eq!([tones[64], tones[128], tones[192]], [16, 32, 48]);
    // Half grey is a checkerboard.
    let half = paper(OneBit::PATTERN, grey(128));
    let first = half.row(0)[0];
    assert!((0..64).all(|y| {
        half.row(y)
            .iter()
            .all(|b| *b == if y % 2 == 0 { first } else { !first })
    }));
    // Green is brighter to the eye than blue.
    let colour = |c| whites(&paper(OneBit::PATTERN, Some(Color::Rgba(c))));
    assert!(colour(Rgba::rgb(0, 255, 0)) > 2 * colour(Rgba::rgb(0, 0, 255)));
}

#[test]
fn a_threshold_has_no_patterns() {
    let look = OneBit {
        tone: Tone::Threshold(100),
    };
    let tones: Vec<u32> = [99, 100].map(|v| whites(&paper(look, grey(v)))).into();
    assert_eq!(tones, [0, 64]);
}
